import { readZip } from "./lib/zip.js";
import { assembleLanguagePack } from "./lib/assemble.js";

const TUMBLED_REPO = "TsFreddie/TUMBLED";
const TRANSLATIONS_REPO = "coredevices/pebbleos-translations";
const TUMBLED_RELEASE_URL = `https://api.github.com/repos/${TUMBLED_REPO}/releases/latest`;
const TRANSLATIONS_RELEASE_URL = `https://api.github.com/repos/${TRANSLATIONS_REPO}/releases/latest`;

const REGION_ORDER = ["SC", "TC", "HC", "J", "K"];
const REGION_NAME = {
  SC: "Simplified Chinese",
  TC: "Traditional Chinese",
  HC: "Hong Kong",
  J: "Japanese",
  K: "Korean",
};

const state = {
  tumbled: null,
  translations: null,
  ready: false,
  busy: false,
  bytesCache: new Map(),
  resultUrl: null,
};

const $ = (id) => document.getElementById(id);

const CORS_RELAY_STORAGE_KEY = "tumbled.corsRelayUrl";

function normalizeRelayUrl(value) {
  const trimmed = (value || "").trim();
  if (!trimmed) return "";
  try {
    const url = new URL(trimmed);
    if (url.protocol !== "https:" && url.protocol !== "http:") return "";
    return url.toString();
  } catch {
    return "";
  }
}

function getCorsRelayUrl() {
  const fromQuery = new URLSearchParams(location.search).get("relay");
  if (fromQuery) {
    const normalized = normalizeRelayUrl(fromQuery);
    if (normalized) return normalized;
  }
  try {
    return normalizeRelayUrl(localStorage.getItem(CORS_RELAY_STORAGE_KEY) || "");
  } catch {
    return "";
  }
}

function relayRequestUrl(relay, targetUrl) {
  const url = new URL(relay);
  url.searchParams.set("url", targetUrl);
  return url.toString();
}

function formatBytes(bytes) {
  if (bytes < 1024) return bytes + " B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KB";
  return (bytes / (1024 * 1024)).toFixed(1) + " MB";
}

function formatDate(iso) {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
}

function localeName(locale) {
  try {
    const tag = locale.replaceAll("_", "-");
    const name = new Intl.DisplayNames([tag], { type: "language" }).of(tag);
    return name || locale;
  } catch {
    return locale;
  }
}

function normalizeRelease(json) {
  return {
    tag: json.tag_name || json.name || "unknown",
    htmlUrl: json.html_url || `https://github.com/${TUMBLED_REPO}/releases`,
    publishedAt: json.published_at || json.created_at || "",
    assets: (json.assets || []).map((asset) => ({
      name: asset.name,
      size: asset.size,
      url: asset.browser_download_url,
    })),
  };
}

async function fetchJson(url) {
  let response;
  try {
    response = await fetch(url, { headers: { Accept: "application/vnd.github+json" } });
  } catch (error) {
    throw new Error("Could not reach api.github.com. Check your connection and reload.");
  }
  if (!response.ok) {
    if (response.status === 403) {
      throw new Error("GitHub API rate limit reached. Wait a few minutes and reload the page.");
    }
    throw new Error("GitHub API returned " + response.status + " for " + url);
  }
  return response.json();
}

function setReleaseCell(id, release) {
  const cell = $(id);
  cell.replaceChildren();
  const link = document.createElement("a");
  link.href = release.htmlUrl;
  link.target = "_blank";
  link.rel = "noreferrer";
  link.textContent = release.tag;
  cell.append(link);
  const date = formatDate(release.publishedAt);
  if (date) cell.append(document.createTextNode(" · " + date));
}

function fillLocaleSelect() {
  const select = $("locale");
  const assets = state.translations.pblAssets;
  select.replaceChildren();
  for (const asset of assets) {
    const option = document.createElement("option");
    option.value = asset.locale;
    option.textContent = asset.locale + " - " + localeName(asset.locale);
    select.append(option);
  }
  select.disabled = assets.length === 0;

  const wanted = new URLSearchParams(location.search).get("locale");
  const browserWanted = (navigator.languages || [navigator.language || ""])
    .map((lang) => lang.replaceAll("-", "_"))
    .map((lang) => lang.toLowerCase());
  let chosen = assets.find((asset) => asset.locale === wanted)?.locale;
  if (!chosen) {
    chosen = assets.find((asset) => browserWanted.includes(asset.locale.toLowerCase()))?.locale;
  }
  if (!chosen) chosen = assets.find((asset) => asset.locale === "zh_CN")?.locale || assets[0]?.locale;
  if (chosen) select.value = chosen;

  $("locale-helper").textContent =
    assets.length + " translation packs from the latest " + TRANSLATIONS_REPO + " release.";
  updateRegionSuggestion(true);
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

function updateRegionSuggestion(initial) {
  const locale = $("locale").value;
  const guess = guessRegion(locale);
  if (guess) {
    $("region").value = guess;
    $("region-helper").textContent =
      guess + " matches " + locale + " (" + REGION_NAME[guess] + "). Change it for another glyph set.";
  } else if (initial) {
    $("region-helper").textContent =
      "Pick the glyph set for the script your translation uses. SC and TC are Simplified and Traditional Chinese.";
  }
}

function fillRegionSelect() {
  const byRegion = new Map(state.tumbled.regionAssets.map((a) => [a.region, a]));
  const select = $("region");
  for (const option of select.options) {
    const asset = byRegion.get(option.value);
    if (asset) option.textContent += " (" + formatBytes(asset.size) + ")";
  }
  select.disabled = state.tumbled.regionAssets.length === 0;
}

function updateButtons() {
  $("assemble").disabled = state.busy || !state.ready;
  const hasFiles = $("file-translation").files.length > 0 && $("file-zip").files.length > 0;
  $("assemble-files").disabled = state.busy || !hasFiles;
}

function setStatus(message) {
  $("status").textContent = message;
}

function clearFeedback() {
  $("error").hidden = true;
  $("error").textContent = "";
  $("fallback").hidden = true;
  setStatus("");
}

function showError(message) {
  const box = $("error");
  box.textContent = message;
  box.hidden = false;
}

function showFallback(zipAsset, translationAsset) {
  $("fallback-text").textContent =
    "Your browser blocked reading GitHub's release download host (a CORS restriction). " +
    "Use the download links below, then choose the two saved files under Use files from your downloads folder.";
  const zipLink = $("fallback-zip-link");
  zipLink.href = zipAsset.url;
  zipLink.textContent = "Download " + zipAsset.name + " (" + formatBytes(zipAsset.size) + ")";
  const trLink = $("fallback-translation-link");
  trLink.href = translationAsset.url;
  trLink.textContent = "Download " + translationAsset.name + " (" + formatBytes(translationAsset.size) + ")";
  $("fallback").hidden = false;
}

function getChoice() {
  return {
    locale: $("locale").value,
    region: $("region").value,
    pack: document.querySelector('input[name="pack"]:checked').value,
  };
}

function getTranslationAsset(locale) {
  return state.translations.pblAssets.find((asset) => asset.locale === locale);
}

function getZipAsset(region) {
  return state.tumbled.regionAssets.find((asset) => asset.region === region);
}

async function getAssetBytes(asset) {
  if (state.bytesCache.has(asset.url)) return state.bytesCache.get(asset.url);
  let response;
  try {
    response = await fetch(asset.url);
  } catch (error) {
    const relay = getCorsRelayUrl();
    if (relay) {
      let relayResponse;
      try {
        relayResponse = await fetch(relayRequestUrl(relay, asset.url));
      } catch (relayError) {
        throw new Error("The CORS relay could not be reached: " + relayError.message);
      }
      if (!relayResponse.ok) {
        throw new Error(
          "The CORS relay returned HTTP " + relayResponse.status + " for " + asset.name,
        );
      }
      const relayed = new Uint8Array(await relayResponse.arrayBuffer());
      state.bytesCache.set(asset.url, relayed);
      return relayed;
    }
    const blocked = new Error("Browser blocked the release download");
    blocked.name = "DownloadBlockedError";
    throw blocked;
  }
  if (!response.ok) {
    throw new Error("GitHub returned HTTP " + response.status + " for " + asset.name);
  }
  const bytes = new Uint8Array(await response.arrayBuffer());
  state.bytesCache.set(asset.url, bytes);
  return bytes;
}

async function assembleAndDownload(zipBytes, translationBytes) {
  const choice = getChoice();
  let entries;
  try {
    entries = await readZip(zipBytes);
  } catch (error) {
    throw new Error("That is not a valid TUMBLED release zip: " + error.message);
  }

  let fontName = "TUMBLED_" + choice.region + "_" + choice.pack + ".pbl";
  let fontBytes = entries.get(fontName);
  if (!fontBytes) {
    const alternative = [...entries.keys()].find((name) =>
      name.toLowerCase().endsWith("_" + choice.pack.toLowerCase() + ".pbl"),
    );
    if (alternative) {
      fontName = alternative;
      fontBytes = entries.get(alternative);
    }
  }
  if (!fontBytes) {
    throw new Error(
      "The zip does not contain " + fontName + ". It contains: " + [...entries.keys()].join(", "),
    );
  }

  const result = assembleLanguagePack(translationBytes, fontBytes);
  const safeLocale = (choice.locale || result.originalName || "language").replace(/[\/:*?"<>|]/g, "_");
  const filename = "TUMBLED_" + safeLocale + "_" + choice.pack + ".pbl";

  if (state.resultUrl) URL.revokeObjectURL(state.resultUrl);
  state.resultUrl = URL.createObjectURL(new Blob([result.bytes], { type: "application/octet-stream" }));

  const link = $("result-download");
  link.href = state.resultUrl;
  link.download = filename;
  link.textContent = "Download " + filename;
  $("result-name").textContent = result.name || result.originalName || "";
  $("result-meta").textContent =
    filename + " · " + formatBytes(result.bytes.length) + " · " +
    "30 resources: STRINGS from the translation, " + result.fontSlots +
    " font slots from TUMBLED (" + result.translationFontSlots + " translation font slots dropped)";
  $("result").hidden = false;

  link.click();
  setStatus("Assembled " + result.name + " and started the download.");
  $("result").scrollIntoView({ behavior: "smooth", block: "nearest" });
}

async function handleAssembleClick() {
  if (state.busy || !state.ready) return;
  clearFeedback();
  const choice = getChoice();
  const translationAsset = getTranslationAsset(choice.locale);
  const zipAsset = getZipAsset(choice.region);
  if (!translationAsset || !zipAsset) {
    showError("Pick a translation and a TUMBLED region first.");
    return;
  }

  state.busy = true;
  updateButtons();
  setStatus("Downloading " + zipAsset.name + " (" + formatBytes(zipAsset.size) + ") and " + translationAsset.name + "...");
  try {
    const [zipBytes, translationBytes] = await Promise.all([
      getAssetBytes(zipAsset),
      getAssetBytes(translationAsset),
    ]);
    setStatus("Assembling...");
    await assembleAndDownload(zipBytes, translationBytes);
  } catch (error) {
    if (error.name === "DownloadBlockedError") {
      setStatus("");
      showFallback(zipAsset, translationAsset);
    } else {
      showError(error.message || String(error));
    }
  } finally {
    state.busy = false;
    updateButtons();
  }
}

async function handleAssembleFilesClick() {
  if (state.busy) return;
  const translationFile = $("file-translation").files[0];
  const zipFile = $("file-zip").files[0];
  if (!translationFile || !zipFile) return;
  clearFeedback();
  state.busy = true;
  updateButtons();
  $("file-status").textContent = "Reading the selected files...";
  try {
    const [translationBytes, zipBytes] = await Promise.all([
      translationFile.arrayBuffer().then((b) => new Uint8Array(b)),
      zipFile.arrayBuffer().then((b) => new Uint8Array(b)),
    ]);
    await assembleAndDownload(zipBytes, translationBytes);
    $("file-status").textContent = "Assembled and downloaded.";
  } catch (error) {
    $("file-status").textContent = error.message || String(error);
  } finally {
    state.busy = false;
    updateButtons();
  }
}

function setupCorsRelayUi() {
  const input = $("cors-relay-url");
  const status = $("cors-relay-status");
  input.value = getCorsRelayUrl();

  $("save-relay").addEventListener("click", () => {
    const normalized = normalizeRelayUrl(input.value);
    if (!normalized) {
      status.textContent = "Enter a valid http(s) URL.";
      return;
    }
    try {
      localStorage.setItem(CORS_RELAY_STORAGE_KEY, normalized);
    } catch {
      status.textContent = "Could not save the URL in this browser.";
      return;
    }
    input.value = normalized;
    status.textContent = "Saved. The next download will use this relay.";
  });

  $("clear-relay").addEventListener("click", () => {
    try {
      localStorage.removeItem(CORS_RELAY_STORAGE_KEY);
    } catch {
      // ignore storage errors
    }
    input.value = "";
    status.textContent = "Relay URL cleared.";
  });
}

async function init() {
  setupCorsRelayUi();
  $("locale").addEventListener("change", () => updateRegionSuggestion(false));
  $("assemble").addEventListener("click", handleAssembleClick);
  $("assemble-files").addEventListener("click", handleAssembleFilesClick);
  $("file-translation").addEventListener("change", updateButtons);
  $("file-zip").addEventListener("change", updateButtons);
  updateButtons();

  try {
    const [tumbledJson, translationsJson] = await Promise.all([
      fetchJson(TUMBLED_RELEASE_URL),
      fetchJson(TRANSLATIONS_RELEASE_URL),
    ]);
    state.tumbled = normalizeRelease(tumbledJson);
    state.translations = normalizeRelease(translationsJson);
    state.tumbled.regionAssets = state.tumbled.assets
      .filter((asset) => /^TUMBLED_(SC|TC|HC|J|K)\.zip$/i.test(asset.name))
      .map((asset) => ({ ...asset, region: asset.name.match(/_([A-Z]+)\.zip$/i)[1].toUpperCase() }))
      .sort((a, b) => REGION_ORDER.indexOf(a.region) - REGION_ORDER.indexOf(b.region));
    state.translations.pblAssets = state.translations.assets
      .filter((asset) => /\.pbl$/i.test(asset.name))
      .map((asset) => ({ ...asset, locale: asset.name.replace(/\.pbl$/i, "") }))
      .sort((a, b) => a.locale.localeCompare(b.locale));

    if (state.tumbled.regionAssets.length === 0) {
      throw new Error("The latest TUMBLED release has no TUMBLED_<region>.zip assets.");
    }
    if (state.translations.pblAssets.length === 0) {
      throw new Error("The latest pebbleos-translations release has no .pbl assets.");
    }

    setReleaseCell("tumbled-release", state.tumbled);
    setReleaseCell("translations-release", state.translations);
    fillRegionSelect();
    fillLocaleSelect();
    state.ready = true;
    updateButtons();
  } catch (error) {
    showError(error.message || String(error));
    $("locale-helper").textContent = "Could not load the latest translation release.";
    $("tumbled-release").textContent = "Unavailable";
    $("translations-release").textContent = "Unavailable";
  }
}

init();
