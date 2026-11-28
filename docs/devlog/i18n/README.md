# Devlog: translating the interface (i18n)

Status, from the plan's own status line: steps 0 to 6 and 8 are done; step 7 (the review of the Italian) is in progress.
The interface has been in English and Italian since v0.7.0; the G-code, its comments and the summary in the file stay English
in every language.

Worked on the branch `i18n` from 11 to 13 Nov 2026 (first commit dce1bf8, the plan; last 102055a) and shipped in v0.7.0
(1c46a68, 14 Nov 2026). The decisions of 12 Nov 2026, from the plan:

1. The English text is the key: `tr("Slow down in tight corners")`.
2. G-code comments and the summary in the file stay in English.
3. Italian is the first language.
4. Right-to-left and CJK languages are out of scope for now.

- [`plan.md`](plan.md): the plan as it was carried out: what there is to translate, the design, the steps (one commit each)
  and the things that need care.
- The current guide is [`docs/translating.md`](../../translating.md): how to add or improve a language. The code is
  `src/i18n.rs` and `locales/`, with the `putia-i18n` tool.

This sprint came before the devlog, so it has no phase files: its commits (`git log --grep=i18n -i`) are the record.
