---
title: Contributing Guide
description: Complete community contribution guide from no-code player participation, UI translations, and Luau patches to Manager and native core development.
---

# Contributing Guide

Welcome to the **Project-Shinkirou / ShinkiEMU** community! Whether you are a visual novel player opening GitHub for the first time, a translator or writer, a localization patch author, or a Rust / C++ / UI systems engineer, there is a clear way to help.

> [!NOTE]
> Project-Shinkirou does **not** accept financial donations. Starring the repository, submitting accurate compatibility reports, helping newcomers in Discussions, and contributing translations, patches, or code PRs are the most valuable ways to support the project.

> [!TIP]
> **New to coding or Git?** Start with the [Player Community Guide](community-guide.md) designed for everyday players—learn how to request games, submit compatibility reports straight from Manager, and help translate right in your browser in under a minute.

## Quick Start with an AI Assistant (No Build Needed)

Open the ShinkiEMU repository folder in an AI coding tool that supports repository skills and describe what you want in plain language. Requesting games, checking compatibility, and drafting redacted bug reports **require no compiling** and no memorizing CLI commands. For example:

> "I'd like to play Summer Pockets on Android. Check support right now, and if someone already requested it, tell me how I can help."

You can also ask:

- "This game starts with a black screen. Check my local diagnostic logs and draft a report safe to post publicly."
- "I don't code. Find an open issue I can help verify with a game I own."
- "Help me fix this issue, compare frames before and after, and prepare a PR draft."

The assistant invokes the repository's built-in skills and prepares tools as needed. Always verify the exact game edition, observed behavior, and redactions yourself before authorizing publication.

[Game / Engine / Feature Request](https://github.com/Project-Shinkirou/ShinkiEMU/issues/new?template=feature_request.yml) · [shinkiemu-community](../../.agents/skills/shinkiemu-community/SKILL.md)

## Four-Level Contribution Ladder

| Level | Audience | What You Can Do | Start Here |
|---|---|---|---|
| **Level 1 · Zero Code** | All visual novel players | Request titles you want to play; test owned games and submit compatibility reports; answer questions in Discussions; file clear bug reports with redacted logs. | [Player Community Guide](community-guide.md) · [Compatibility Report](https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml) |
| **Level 2 · Docs & Translations** | Writers & translators | Polish trilingual documentation under `docs/{zh-cn,en,ja}/`; expand or refine Manager's English and Japanese UI translations (`.po`). | [Manager UI Translations (`.po`)](#manager-ui-translations-po) |
| **Level 3 · Patches & Metadata** | Translation teams & scripters | Author sandboxed Luau patch recipes bound to VNDB release fingerprints, or add release presets to `shinki-metadata` for review. | [Luau Patch Authoring Guide](patch-authoring.md) · [Metadata & Patches](metadata.md) |
| **Level 4 · Code & Cores** | Rust / C++ / Slint engineers | Improve Manager UI, add engine detection rules (`shinki-emu-probe`), expand filters / live translation / store providers, maintain CoreKit ABI/SDK, or build/port native cores. | [Architecture Guide](architecture.md) · [Core Development Guide](core-development.md) |

## Repository Architecture at a Glance

```mermaid
flowchart LR
  UI["Source/Manager<br/>Slint UI · Library · Filters · Core Host"] --> Probe["shinki-emu-probe<br/>Read-Only 100-Family Detection"]
  UI --> Prov["Source/Providers<br/>Metadata · Steam · DLsite · Live Translation"]
  UI --> Tools["Source/Tools & Programs<br/>Patch · Pack · Headless"]
  UI <-->|"C ABI v4 (shinki_emu_query)"| Cores["Independent Core Repos<br/>shinki-emu-* & Third-Party Forks"]
  CoreKit["ShinkiEMU-CoreKit<br/>C ABI v4 · Rust SDK · Core CI"] --> UI
  CoreKit --> Cores
  Meta["shinki-metadata"] -. "v1/v2 Snapshot Sync" .-> UI
```

See [Architecture & Source Tour](architecture.md) for a breakdown of every subsystem and all 21 Cargo workspace crates.

## Quick Local Development Checks

Run these from the repository root. Run only checks relevant to the Manager or tool crates you modified to avoid pulling in unrelated native dependencies:

```sh
cargo xtask matrix
cargo check --locked -p shinki-emu-manager
cargo test --locked -p xtask
cargo xtask metadata validate
```

See [Build from Source](build-and-release.md) for platform prerequisites and packaging setup, [CLI Reference](cli-reference.md) for full CLI flags and environment variables, and the root [CONTRIBUTING.md](../../CONTRIBUTING.md) for Windows and Android PR gates.

## Manager UI Translations (`.po`)

Manager uses Simplified Chinese as its source language (both Slint `@tr("…")` and Rust `tr!("…")` use Simplified Chinese as `msgid`). English and Japanese translations live in:

- `Source/Manager/shinki-emu-manager-ui-slint/translations/en/LC_MESSAGES/shinki-emu-manager-ui-slint.po`
- `Source/Manager/shinki-emu-manager-ui-slint/translations/ja/LC_MESSAGES/shinki-emu-manager-ui-slint.po`

Whenever you add or edit a UI string, update both `.po` files—missing or empty translations fail the build with `SHINKI_EMU_I18N_MISSING`. Keep each `msgid` as a complete sentence, preserve `{}` or `{0}`/`{1}` placeholders intact, and align terminology with `docs/en/` and `docs/ja/`. Never compare translated display strings in business logic.

## Branching, PRs & External Core Rules

- **Main repository PRs (Manager / tools / docs)**: Branch from `main` with focused changes. Describe **behavior changes, reproduction steps, and exact commands run** in the PR body, keeping source changes, regression tests, and trilingual docs in sync. Never commit temporary screenshots, logs, hashes, or runtime artifacts.
- **Cross-repository routing & upstream collaboration ([shinkiemu-upstream](../../.agents/skills/shinkiemu-upstream/SKILL.md))**:
  - Portable engine script, rendering, or save fixes → send to the **upstream project** first;
  - ShinkiEMU host adaptation and packaging → submit to the owning **independent core repository** (see [`build/core-producers.toml`](../../build/core-producers.toml));
  - Shared C ABI, Rust SDK, or core build tooling → submit to [`ShinkiEMU-CoreKit`](https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit);
  - Directory probing, Manager UI, store/translation/filter providers, and the patch runner → submit to **this repository (`ShinkiEMU`)**;
  - Compatibility reports, core catalog entries, and Luau patch recipes → submit to [`shinki-metadata`](https://github.com/Project-Shinkirou/shinki-metadata).
- **Attribution**: Prefer having contributors open their own PRs, or ask a maintainer to forward them. Preserve original authors, valid trailers, and origin links, distinguishing implementation, testing, and reporting. Follow upstream AI policies and verify attribution before merging or squashing.
- **Building or porting a core**: Read the [Core Development & Engine Porting Guide](core-development.md) alongside the repository skills [shinkiemu-new-core](../../.agents/skills/shinkiemu-new-core/SKILL.md) and [shinkiemu-integrate-existing-core](../../.agents/skills/shinkiemu-integrate-existing-core/SKILL.md).

## AI / Agent-Assisted Contributions

Thoughtful use of AI coding assistants is welcome, and this repository ships a full set of workflow skills under [`.agents/skills/`](../../.agents/skills/). Every PR meets the same engineering standard:

1. You understand the changes thoroughly and can respond to review feedback;
2. Every reported build, check, and regression test was genuinely executed against real backends—never skipped or fabricated;
3. Licensing, upstream attribution, and sensitive-data boundaries are strictly respected.

## Licensing & Sensitive Data Boundaries

- Preserve complete author attribution, upstream provenance, and licenses; verify redistribution rights before adding any dependency or bundled asset.
- **Never commit** commercial game assets, script text, commercial saves, decryption keys, private configs, decoded exports, or unredacted logs. Automated tests must use publicly licensed or synthetic fixtures only.
- Compatibility reports and Luau patch submissions follow the review pipeline in [Metadata & Patches](metadata.md).
