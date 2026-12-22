## Localization

User-facing text comes from `src/locales/en.json` (whisper-i18n). After changing it, update the other languages with `node_modules/whisper-i18n/skills/whisper-translate/SKILL.md` and the rules in `src/locales/TRANSLATING.md`; `npm run check:locales` must pass.
