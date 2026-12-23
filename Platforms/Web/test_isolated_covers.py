"""Run with a staged site root and Playwright Chrome. Both HTTP servers omit COEP."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import sys
import threading

from playwright.sync_api import sync_playwright


class Site(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


class Images(Site):
    def do_GET(self):
        self.server.cookies[self.path] = self.headers.get("Cookie")
        self.send_response(200)
        self.send_header("Content-Type", "image/svg+xml")
        if self.path == "/private":
            self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.end_headers()
        self.wfile.write(b'<svg xmlns="http://www.w3.org/2000/svg" width="23" height="37"/>')


def run(root):
    host = ("127.0.0.1", 0)
    with ThreadingHTTPServer(host, partial(Site, directory=root)) as site, \
            ThreadingHTTPServer(host, Images) as images, sync_playwright() as pw:
        for server in (site, images):
            threading.Thread(target=server.serve_forever, daemon=True).start()
        browser = pw.chromium.launch(channel="chrome")
        url = f"http://127.0.0.1:{site.server_port}/shinkiemu/manager/stable/"
        for isolated in (False, True):
            images.cookies = {}
            ctx = browser.new_context()
            ctx.add_cookies([dict(name="sample", value="test", url=url.split("/shinkiemu")[0])])
            page = ctx.new_page()
            page.goto(url if isolated else url + "?isolation=off", wait_until="commit")
            page.wait_for_function("typeof shinki === 'function' && !document.querySelector('#splash')")
            assert page.evaluate("crossOriginIsolated") == isolated
            widths = page.evaluate("""async origin => {
              // Keep the synthetic frame alive while the real library refreshes.
              shinkiPosterFrame(42, true)
              window.shinkiPosterFrame = () => {}
              const local = URL.createObjectURL(new Blob(
                ['<svg xmlns="http://www.w3.org/2000/svg" width="29" height="43"/>'],
                {type: 'image/svg+xml'}))
              const widths = await Promise.all([origin+'/public',origin+'/private',local].map(async (src,i)=>{
                shinkiPoster('fixture'+i,'grid',JSON.stringify([src]),i*80,10,70,100,0,400,42)
                const image = document.querySelector('[data-game-id=fixture'+i+']')
                try { await image.decode() } catch {}
                return image.naturalWidth
              }))
              URL.revokeObjectURL(local)
              return widths
            }""", f"http://127.0.0.1:{images.server_port}")
            print(isolated, widths, images.cookies)
            assert widths == [23, 0, 29]
            assert images.cookies["/public"] == (None if isolated else "sample=test")
            ctx.close()
        browser.close()
        for server in (site, images):
            server.shutdown()


if __name__ == "__main__":
    run(sys.argv[1])
