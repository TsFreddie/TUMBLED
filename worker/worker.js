// TUMBLED release CORS relay for Cloudflare Workers (free plan).
//
// The browser page cannot read GitHub release assets directly because
// release-assets.githubusercontent.com sends no Access-Control-Allow-Origin.
// This tiny worker fetches one allowed GitHub URL and adds the CORS headers.
//
// GET <worker>/?url=https%3A%2F%2Fgithub.com%2FTsFreddie%2FTUMBLED%2Freleases%2Fdownload%2F...

const ALLOWED_HOSTS = new Set(["github.com", "api.github.com", "release-assets.githubusercontent.com"]);

const cors = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, OPTIONS",
  "Access-Control-Allow-Headers": "*",
  "Access-Control-Expose-Headers": "Content-Length, Content-Disposition, ETag, Last-Modified",
};

const text = (message, status, extra = {}) =>
  new Response(message, {
    status,
    headers: { ...cors, "content-type": "text/plain; charset=utf-8", ...extra },
  });

function allowedTarget(url) {
  if (url.protocol !== "https:") return false;
  const host = url.hostname.toLowerCase();
  if (host === "github.com") {
    // Only release downloads, not arbitrary GitHub pages or API calls.
    return /^\/[^/]+\/[^/]+\/releases\/download\//.test(url.pathname);
  }
  if (host === "api.github.com") return true;
  if (host.endsWith(".githubusercontent.com")) return true;
  return ALLOWED_HOSTS.has(host);
}

export default {
  async fetch(request) {
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: cors });
    if (request.method !== "GET") return text("Only GET is allowed.", 405);

    const requestUrl = new URL(request.url);
    const target = requestUrl.searchParams.get("url");
    if (!target) return text("Usage: GET /?url=<GitHub release asset URL>", 400);

    let url;
    try {
      url = new URL(target);
    } catch {
      return text("The url parameter is not a valid URL.", 400);
    }
    if (!allowedTarget(url)) {
      return text("Only GitHub release asset URLs are allowed.", 403);
    }

    let response;
    try {
      response = await fetch(url.toString(), {
        redirect: "follow",
        headers: { "User-Agent": "TUMBLED-language-pack-assembler" },
      });
    } catch (error) {
      return text("Could not reach GitHub: " + error.message, 502);
    }

    const out = new Response(response.body, response);
    out.headers.set("Access-Control-Allow-Origin", "*");
    out.headers.set(
      "Access-Control-Expose-Headers",
      "Content-Length, Content-Disposition, ETag, Last-Modified",
    );
    out.headers.set("Cache-Control", "public, max-age=300");
    return out;
  },
};
