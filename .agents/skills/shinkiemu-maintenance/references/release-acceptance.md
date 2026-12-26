# Release and delivery checks

Use the applicable stages of the [release runbook](../../../../docs/en/release-runbook.md). A local build or review request ends at the requested boundary. Do not trigger publication, metadata changes or CI to fill a missing evidence field.

## Before release

- Check the actual caller workflow and selected commit. For standalone v2 releases, verify the producer assignment, release identity and runtime descriptor in shinki-metadata. Only for existing Manager build recipes, match the [target inventory](../../../../build/cores.toml) to the producer's supported targets, blocked reasons and mobile assembly inputs. Reconcile [producer and host pins](../../../../build/core-producers.toml) with the adapter commit, upstream identity and CoreKit revision. Explain intentional differences.
- Confirm ownership and authorized scope before publishing, changing distribution metadata or writing to an organization fork. Check existing public tags, assets and sequences. Manager and first-party tags use bare SemVer. Agree on the next external `<upstream-version>-shinki-<sequence>` independently of the upstream ref. Preserve published history.
- For Manager check the release plan against the [workflow](../../../../.github/workflows/release.yml), including source commit, target scope and mobile inputs. For standalone core delivery verify the required Manager release is public. Check licenses, notices, corresponding source and actual signing requirements. Keep signing material private.
- Run focused local checks first, including actionlint for workflow edits. Follow [CI limits](../../../../AGENTS.md) for existing runs, representative PR checks, release matrices and staggering. Inspect the failed job before retrying only transient failures. Stop dispatches on permission or abuse warnings.

## CoreKit producer CI

- Native producers use a thin locked Rust package with a tracked runtime descriptor and build.rs reporting the actual library, resources and notices in core-build.json. Run .shinki/core-ci.py through CoreKit's reusable core-ci.yml. Pin the workflow, tools checkout and core-publish.yml to the same reviewed full commit. Keep target setup shared, engine flags and dependencies local. Preserve cargo.jsonl, closure, receipt and release identity. Never duplicate the packager or skip common verification.
- CoreKit builds one requested target per call. Derive the release matrix and exact publisher target list from one reviewed inventory. A hard-coded Windows runner, Python argument choice or publisher list silently drops other platforms. Keep one representative PR check separate from release coverage. Do not run a second branch build for tag publication. Run actionlint locally and stagger owner releases.
- Review Windows x64, Linux x64, both macOS and both Android architectures, iOS device and OpenHarmony ARM64, plus Web. Stage desktop and Android as standalone. Archive verified iOS and OpenHarmony signed-input ZIPs for assembly. Check Web bindings, storage, threading and audio before adding a verified Web package. Record concrete blockers and test scope for every omitted target. Never infer portability from a host-only test or a successful cargo check. Check ABI exports and load the actual package through Manager.
- Verify public assets against the catalog and portal. Use the core's product name for display and keep its engine family separate. Replace temporary integration rows as reviewed packages enter the catalog. Report compilation, assembly, real game rendering and device tests separately.

## Verify the consumer

For each target record the exact build, package, signing or integrity checks, ABI load, runtime evidence and blockers separately. Exercise desktop and Android v2 packages via Manager import or download. For iOS and OHOS distinguish the zero-core base from a signed assembly. Check the assembly receipt and run `shinki-pack verify` on the assembled artifact.

For runnable cores require a real game open and inspected rendering evidence. Record the selected implementation, sample, scene or input progression and local capture reference. Check affected lifecycle, storage and media on the relevant device. Distinguish headless replay, hardware checks and build-only results. Report actual reasons for untested cases. Keep the existing release checks and disclose known gaps. Full-route perfection is a separate claim.

## Track delivery

Report each applicable stage as confirmed, failed, pending or unverified, with a link, hash or local observation. Stop at the last verified stage for completion claims.

| Stage | Evidence |
|---|---|
| Tagged | Exact immutable tag and resolved source commit |
| Built | Matching workflow run and required jobs for the release scope |
| Published | Public release and expected assets accessible to recipients |
| Download verified | Downloaded bytes match the recorded size and SHA-256. Check manifest, target and source identity. |
| Catalog available | For cataloged cores verify the accepted metadata record and the live v3 catalog (v2 package manifest) including the exact target, version, URL, size and digest. A pending PR is insufficient. |
| Usable in Manager | In an isolated profile verify discovery, installation, activation and real launch from the intended distribution path. For bundled platforms verify the assembled app on the target. |

Distinguish a core ZIP that works locally from a verified catalog install. Record the failing stage when publication or propagation stalls. Never move a public tag, replace a published asset or create a diagnostic retry tag.


## Cross builds and browser candidates

- Before a manual run check `gh api repos/OWNER/REPO/actions/permissions --jq .enabled`, the workflow registered on the default branch, and runs at the adapter SHA. A dispatch URL can exist with zero jobs when repository Actions are disabled. Confirm the job list and labels.
- On CoreKit revisions supporting `SHINKI_BUILD_RUNNERS`, map the original target triple to an available host with the required SDK. For example, an Intel Mac can build the ARM64 slice with `{"aarch64-apple-darwin":"macos-15-intel"}`. Check the staged Mach-O architecture and the actual job label. Preserve the target in the publication inventory. Record whether the override remains configured.
- `verify-dynamic-load: false` disables native loading. Leave descriptor verification enabled where applicable. The shared workflow skips foreign execution with platform setup. Producer scripts must honor `SHINKI_VERIFY_DYNAMIC_LOAD` while retaining static checks. Record skipped loading as untested.
- For threaded browser candidates, verify the pinned Manager packager, CoreKit revision, Emscripten release and Rust nightly with rebuilt std. Test the actual tracked descriptor location, every logical implementation and the complete ZIP through Manager's isolated worker. Check bounded file reads, shared-memory frame copies, input, clocked null PCM, save grants and shutdown. A successful open with only a black canvas is insufficient. Record visual changes and PCM consumption separately.

### Publication preflight

- Verify the exact repository owner, visibility, immutable tag ancestry and effective release permissions before scheduling builds. Publishing a private source repository is a separate decision. Check all refs, retained workflow logs and artifacts before an authorized visibility change. If the publisher receives a permission error, stop dispatches and preserve the accepted artifacts for an authorized maintainer.
- Compare the reviewed platform plan to the full artifact roster. A loader DLL that invokes a missing worker does not pass. Check worker paths after installation, transitive libraries, executable mode, fonts, codecs, redistribution notices and corresponding sources.
- When reusing a CI artifact, verify the workflow, commit, artifact ID and digest, then use the pinned CoreKit verifier and publisher. Verify the published bytes again. Check the live index by the exact `cores.json` path, since a feed can also contain compatibility and patch files. Compare each target and digest with the public release and inspect signed-host inputs separately.
