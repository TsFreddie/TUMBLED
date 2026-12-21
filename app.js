import { readZip } from "./lib/zip.js";
import { compilePo } from "./lib/po.js";
import { assembleLanguagePackFromStrings } from "./lib/assemble.js";

const TRANSLATIONS_API =
  "https://api.github.com/repos/coredevices/pebbleos-translations/contents?ref=main";
const TRANSLATIONS_RAW =
  "https://raw.githubusercontent.com/coredevices/pebbleos-translations/main";
const TUMBLED_CDN = "https://cdn.jsdelivr.net/gh/TsFreddie/TUMBLED@gh-pages/zips";

const REGION_ORDER = ["SC", "TC", "HC", "J", "K"];
const WATCHES = [
  { code: "P2D", label: "Pebble 2 Duo" },
  { code: "PT2", label: "Pebble Time 2" },
];
const PACK_SUFFIX = [
  { suffix: "", key: "full" },
  { suffix: "_LITE", key: "lite" },
];

const FALLBACK_LOCALES = [
  "ar_AA", "bg_BG", "ca_ES", "cs_CZ", "da_DK", "de_DE", "en_IL", "en_SA",
  "en_TW", "es_ES", "fr_CA", "fr_FR", "id_ID", "is_IS", "it_IT", "ja_JP",
  "nb_NO", "nl_NL", "pl_PL", "pt_PT", "ru_RU", "sk_SK", "sv_SE", "tr_TR",
  "uk_UA", "zh_CN", "zh_Hant",
];

const TEXT = {
  "zh-CN": {
    title: "TUMBLED 语言包组装器",
    translation: "翻译语言",
    fontpack: "字体包",
    download: "下载 .pbl",
    loading: "加载中…",
    working: "正在生成…",
    done: "已下载：{file}",
    error: "出错：{message}",
    source: "翻译源",
    full: "完整",
    lite: "精简",
    regions: { SC: "简体中文", TC: "繁体中文", HC: "香港繁体", J: "日文", K: "韩文" },
  },
  "zh-TW": {
    title: "TUMBLED 語言包組裝器",
    translation: "翻譯語言",
    fontpack: "字體包",
    download: "下載 .pbl",
    loading: "載入中…",
    working: "正在產生…",
    done: "已下載：{file}",
    error: "出錯：{message}",
    source: "翻譯源",
    full: "完整",
    lite: "精簡",
    regions: { SC: "簡體中文", TC: "繁體中文", HC: "香港繁體", J: "日文", K: "韓文" },
  },
};

const state = {
  lang: "zh-CN",
  locales: [],
  version: null,
  ghPagesSha: null,
  busy: false,
  status: null,
};

const $ = (id) => document.getElementById(id);

function t(key, vars = {}) {
  const value = TEXT[state.lang][key];
  return value.replace(/\{(\w+)\}/g, (_, name) => String(vars[name] ?? ""));
}

function setStatus(key, vars = {}, isError = false) {
  state.status = { key, vars, isError };
  renderStatus();
}

function renderStatus() {
  const el = $("status");
  if (!state.status) {
    el.textContent = "";
    el.classList.remove("error");
    return;
  }
  el.textContent = t(state.status.key, state.status.vars);
  el.classList.toggle("error", state.status.isError);
}

function renderVersion() {
  const el = $("version");
  if (!state.version) {
    el.textContent = "";
    return;
  }
  const commit = (state.version.translationCommit || "").slice(0, 8);
  el.textContent =
    "TUMBLED " + state.version.tumbled + " · " + t("source") + " " +
    (state.version.translationDate || "") + " · " + commit;
}

function localeLabel(locale) {
  const tag = locale.replace("_", "-");
  try {
    const name = new Intl.DisplayNames([state.lang === "zh-TW" ? "zh-TW" : "zh-CN"], {
      type: "language",
    }).of(tag);
    if (name) return name + " (" + locale + ")";
  } catch {
    // fall through
  }
  return locale;
}

function fillTranslationOptions() {
  const select = $("translation");
  const previous = select.value;
  select.replaceChildren();
  for (const locale of state.locales) {
    const option = document.createElement("option");
    option.value = locale;
    option.textContent = localeLabel(locale);
    select.append(option);
  }
  select.disabled = state.locales.length === 0;
  if (previous && state.locales.includes(previous)) select.value = previous;
  else if (/-(tw|hk)|hant/i.test(navigator.language || "") && state.locales.includes("zh_Hant")) select.value = "zh_Hant";
  else if (state.locales.includes("zh_CN")) select.value = "zh_CN";
  else if (state.locales.length) select.value = state.locales[0];
}

function guessRegion(locale) {
  const lower = locale.toLowerCase();
  if (lower === "en_tw") return "TC";
  if (lower === "zh_cn" || lower === "zh_hans") return "SC";
  if (lower === "zh_hant" || lower === "zh_tw") return "TC";
  if (lower === "zh_hk") return "HC";
  if (lower.startsWith("ja")) return "J";
  if (lower.startsWith("ko")) return "K";
  return null;
}

function fillFontpackOptions() {
  const select = $("fontpack");
  const previous = select.value;
  select.replaceChildren();
  for (const region of REGION_ORDER) {
    for (const watch of WATCHES) {
      for (const pack of PACK_SUFFIX) {
        const option = document.createElement("option");
        option.value = region + "|" + watch.code + pack.suffix;
        option.textContent =
          TEXT[state.lang].regions[region] + " · " + watch.label + " · " + t(pack.key);
        select.append(option);
      }
    }
  }
  if (previous) select.value = previous;
  select.disabled = state.locales.length === 0;
}

function setSuggestedFontpack() {
  const locale = $("translation").value;
  const suggested = guessRegion(locale) || "SC";
  const value = suggested + "|P2D";
  if (![...$("fontpack").options].some((o) => o.value === value)) return;
  if (!$("fontpack").value || $("fontpack").value.split("|")[0] !== suggested) $("fontpack").value = value;
}

function applyLanguage(lang) {
  state.lang = lang;
  document.documentElement.lang = lang === "zh-TW" ? "zh-TW" : "zh-CN";
  document.title = t("title");
  $("title").textContent = t("title");
  document.querySelector('label[for="translation"]').textContent = t("translation");
  document.querySelector('label[for="fontpack"]').textContent = t("fontpack");
  $("download").textContent = t("download");
  for (const button of document.querySelectorAll(".lang-switch button")) {
    button.setAttribute("aria-pressed", String(button.dataset.lang === lang));
  }
  if (state.locales.length) {
    fillTranslationOptions();
    fillFontpackOptions();
  } else {
    for (const select of [$("translation"), $("fontpack")]) {
      if (select.options[0]) select.options[0].textContent = t("loading");
    }
  }
  renderVersion();
  renderStatus();
}

function setBusy(busy) {
  state.busy = busy;
  $("download").disabled = busy || state.locales.length === 0;
  $("translation").disabled = busy || state.locales.length === 0;
  $("fontpack").disabled = busy || state.locales.length === 0;
}

async function loadLocales() {
  try {
    const response = await fetch(TRANSLATIONS_API, {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!response.ok) throw new Error("HTTP " + response.status);
    const json = await response.json();
    if (!Array.isArray(json)) throw new Error("bad response");
    const locales = json
      .filter((item) => item.type === "dir" && /^[a-z]{2,3}_[A-Za-z]{2,4}$/.test(item.name))
      .map((item) => item.name);
    if (!locales.length) throw new Error("no locales");
    return locales.sort((a, b) => a.localeCompare(b));
  } catch {
    return FALLBACK_LOCALES.slice();
  }
}

async function loadVersion() {
  try {
    const response = await fetch(new URL("./zips/version.json", import.meta.url));
    if (!response.ok) return null;
    return await response.json();
  } catch {
    return null;
  }
}

async function loadBranchSha() {
  try {
    const response = await fetch("https://api.github.com/repos/TsFreddie/TUMBLED/branches/gh-pages");
    if (!response.ok) return null;
    const json = await response.json();
    return json.commit && json.commit.sha ? json.commit.sha : null;
  } catch {
    return null;
  }
}

async function fetchTranslationPo(locale) {
  const response = await fetch(TRANSLATIONS_RAW + "/" + encodeURIComponent(locale) + "/tintin.po");
  if (!response.ok) throw new Error("HTTP " + response.status);
  return await response.text();
}

async function fetchZip(region) {
  const name = "TUMBLED_" + region + ".zip";
  const candidates = [];
  if (state.ghPagesSha) {
    candidates.push("https://cdn.jsdelivr.net/gh/TsFreddie/TUMBLED@" + state.ghPagesSha + "/zips/" + name);
  }
  candidates.push(TUMBLED_CDN + "/" + name);
  candidates.push(new URL("./zips/" + name, import.meta.url).href);
  let last = "unknown error";
  for (const url of candidates) {
    try {
      const response = await fetch(url);
      if (response.ok) return new Uint8Array(await response.arrayBuffer());
      last = "HTTP " + response.status + " from " + url;
    } catch (error) {
      last = error.message;
    }
  }
  throw new Error(last);
}

function triggerDownload(bytes, filename) {
  const url = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}

async function onSubmit(event) {
  event.preventDefault();
  if (state.busy || !state.locales.length) return;
  const locale = $("translation").value;
  const [region, ...rest] = $("fontpack").value.split("|");
  const pack = rest.join("|");
  if (!locale || !region || !pack) return;

  setBusy(true);
  setStatus("working");
  try {
    const [poText, zipBytes] = await Promise.all([
      fetchTranslationPo(locale),
      fetchZip(region),
    ]);
    const strings = compilePo(poText, locale);
    const entries = await readZip(zipBytes);
    const fontName = "TUMBLED_" + region + "_" + pack + ".pbl";
    const fontBytes = entries.get(fontName);
    if (!fontBytes) throw new Error("missing " + fontName);
    const result = assembleLanguagePackFromStrings(strings, fontBytes);
    const filename = "TUMBLED_" + locale + "_" + pack + ".pbl";
    triggerDownload(result.bytes, filename);
    setStatus("done", { file: filename });
  } catch (error) {
    setStatus("error", { message: error.message || String(error) }, true);
  } finally {
    setBusy(false);
  }
}

async function init() {
  try {
    const saved = localStorage.getItem("tumbled.uiLang");
    if (saved === "zh-TW" || saved === "zh-CN") state.lang = saved;
    else if (/-(tw|hk)|hant/i.test(navigator.language || "")) state.lang = "zh-TW";
  } catch {
    // ignore
  }
  applyLanguage(state.lang);

  for (const button of document.querySelectorAll(".lang-switch button")) {
    button.addEventListener("click", () => {
      applyLanguage(button.dataset.lang);
      try { localStorage.setItem("tumbled.uiLang", button.dataset.lang); } catch {}
    });
  }
  $("translation").addEventListener("change", setSuggestedFontpack);
  $("form").addEventListener("submit", onSubmit);

  const [locales, version, sha] = await Promise.all([loadLocales(), loadVersion(), loadBranchSha()]);
  state.locales = locales;
  state.version = version;
  state.ghPagesSha = sha;
  fillTranslationOptions();
  fillFontpackOptions();
  setSuggestedFontpack();
  setBusy(false);
  renderVersion();
}

init();
