# README and demo release checklist

[Issue #27](https://github.com/KyrboForge/aoc-toolkit/issues/27) tracks the
public README, branding, and recordings. The README is now the product
landing page, with the longer reference material in the
[documentation index](README.md). Preserve its maintainer-approved
AI-assisted development and Advent of Code acknowledgements in release
materials. Those materials are tracked in [issue #70](https://github.com/KyrboForge/aoc-toolkit/issues/70).

## Final recordings and review

- Complete [the TUI simplification and visual review (#89)](https://github.com/KyrboForge/aoc-toolkit/issues/89)
  and obtain maintainer approval at the intended recording dimensions before
  recording final assets. Record the approved executable with the
  [VHS harness](../demos/README.md) and isolated synthetic fixtures.
- Reproduce every scenario: hero (10–15s), watch, benchmark (10–15s),
  submit browser fallback, quickstart (15–25s), daily workflow (15–20s), and
  themes (5–10s). Show real
  toolkit output. Use offline sample data for verified stars and any
  submission workflow shown. Demos must never access real credentials,
  caches, inputs, puzzle text, or answers.
- Keep a consistent terminal frame and readable type at roughly 800–1200px
  wide. Provide static alternatives and descriptive alt text. Target 5 MB or
  smaller for the hero and smaller secondary GIFs where feasible. Record
  measured sizes and explain any exceptions. Optional MP4/WebM exports can
  reuse the same recordings.
- Review the rendered GitHub README in light and dark themes at mobile and
  desktop widths. Check asset loading, readable text, links, static fallbacks,
  and layout. Check that the packaged crate excludes development media and
  that public README image links resolve outside the repository checkout.
- Obtain maintainer approval of the rendered README and recordings before
  closing #27. Reuse those assets for the post-release showcase and community
  handoff. Check the [Ratatui Showcase guidance](https://ratatui.rs/showcase/apps/)
  at that time. Showcase acceptance is outside the release criteria.
