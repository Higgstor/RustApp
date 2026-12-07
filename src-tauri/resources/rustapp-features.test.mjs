// Run: node --test src-tauri/resources/rustapp-features.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const themes = require("./themes.js");
const snippets = require("./snippets.js");
const translate = require("./translate.js");
const chatNotes = require("./chat_notes.js");
const voice = require("./voice.js");

test("theme engine defines 10 built-in themes including OLED pure black and compact mode", () => {
  const ids = Object.keys(themes.THEMES);
  assert.equal(ids.length, 10);
  assert.ok(ids.includes("oled"));
  assert.ok(ids.includes("soft-light"));
  const oledCss = themes.buildThemeCss("oled", false);
  assert.match(oledCss, /#000000/);
  const compactCss = themes.buildThemeCss("default", true);
  assert.match(compactCss, /Compact Chat List/);
  assert.equal(themes.buildThemeCss("default", false), "");
});

test("quick-reply snippets detect /triggers and filter matches", () => {
  const list = [
    { trigger: "/iban", text: "TR00 1234" },
    { trigger: "/adres", text: "Istanbul" },
    { trigger: "/selam", text: "Merhaba!" },
  ];
  assert.equal(snippets.findTriggerToken("Merhaba /ib"), "/ib");
  assert.equal(snippets.findTriggerToken("/iban"), "/iban");
  assert.equal(snippets.findTriggerToken("https://example.com/iban"), null);
  assert.equal(snippets.matchSnippets(list, "/ib").length, 1);
  assert.equal(snippets.findExactSnippet(list, "/ADRES").text, "Istanbul");
  assert.equal(snippets.findExactSnippet(list, "/none"), null);
});

test("in-chat translate exposes labels for all 8 languages", () => {
  for (const code of ["en", "tr", "pt-BR", "es", "de", "fr", "ar", "id"]) {
    assert.ok(translate.LABELS[code]?.btn, `missing translate label for ${code}`);
    assert.ok(chatNotes.LABELS[code]?.title, `missing chat_notes label for ${code}`);
    assert.ok(voice.LABELS[code]?.download, `missing voice label for ${code}`);
  }
});

test("chat notes normalizes keys cleanly", () => {
  assert.equal(chatNotes.normalizeKey("  Ahmet Yılmaz  "), "ahmet yılmaz");
  assert.equal(chatNotes.normalizeKey(""), "");
});

test("voice controls validate custom speeds (1.25x, 1.75x, 2.5x) and filenames", () => {
  assert.deepEqual(voice.SPEEDS, [1, 1.25, 1.5, 1.75, 2, 2.5]);
  assert.equal(voice.sanitizeSpeed(1.75), 1.75);
  assert.equal(voice.sanitizeSpeed(2.5), 2.5);
  assert.equal(voice.sanitizeSpeed(99), 1);
  assert.equal(voice.extensionForMime("audio/ogg; codecs=opus"), "ogg");
  assert.equal(voice.extensionForMime("audio/mpeg"), "mp3");
  const name = voice.voiceFilename(new Date(2026, 11, 7, 13, 45, 9), "audio/ogg");
  assert.equal(name, "voice-20261207-134509.ogg");
});
