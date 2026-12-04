package org.shinkirou.shinkiemu

import java.io.InputStream
import java.net.URL
import javax.net.ssl.HttpsURLConnection

/** The app's default connection follows Android's per-app network and proxy policy. */
class ShinkiCoreConnection(url: String) {
    private val connection = (URL(url).openConnection() as HttpsURLConnection).apply {
        instanceFollowRedirects = false
        connectTimeout = 20_000
        readTimeout = 60_000
        setRequestProperty("Accept-Encoding", "identity")
    }
    private var stream: InputStream? = null

    fun status(): Int = connection.responseCode
    fun location(): String? = connection.getHeaderField("Location")
    fun length(): Long = connection.contentLengthLong

    fun read(buffer: ByteArray): Int {
        val input = stream ?: connection.inputStream.also { stream = it }
        return input.read(buffer)
    }

    fun close() {
        try {
            stream?.close()
        } finally {
            connection.disconnect()
        }
    }
}
