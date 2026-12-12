import assert from 'node:assert/strict';
import test from 'node:test';
import { STRINGS, SUPPORTED_LANGS, getLangPack } from './app-i18n.js';

test('RustApp v2.0 i18n: all 8 languages exist and match English keys', () => {
  assert.deepEqual(SUPPORTED_LANGS, ['tr', 'en', 'es', 'pt-BR', 'de', 'fr', 'ar', 'id']);
  const enKeys = Object.keys(STRINGS.en).sort();
  const enThemeKeys = Object.keys(STRINGS.en.themes).sort();

  for (const code of SUPPORTED_LANGS) {
    const pack = getLangPack(code);
    assert.deepEqual(Object.keys(pack).sort(), enKeys, `Missing/extra keys in ${code}`);
    assert.deepEqual(
      Object.keys(pack.themes).sort(),
      enThemeKeys,
      `Missing/extra theme keys in ${code}`,
    );
    for (const k of enKeys) {
      if (k === 'themes') continue;
      assert.ok(
        typeof pack[k] === 'string' && pack[k].trim().length > 0,
        `Empty string for ${code}.${k}`,
      );
    }
  }
});
