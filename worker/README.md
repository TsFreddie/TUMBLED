# TUMBLED release CORS relay

A tiny Cloudflare Worker for the optional CORS relay field on the assembler
page. GitHub's release download host does not send CORS headers, so a browser
cannot read a release zip directly. This worker fetches one allowlisted GitHub
release URL and adds the CORS headers.

## Deploy (free)

The Cloudflare Workers free plan includes 100,000 requests per day and 10 ms
CPU time per request: https://developers.cloudflare.com/workers/platform/limits/

```sh
cd worker
npx wrangler login   # once
npx wrangler deploy
```

Wrangler prints a URL such as
`https://tumbled-release-proxy.<your-subdomain>.workers.dev`. Paste that URL
into the "CORS relay (Cloudflare Worker)" box on the page and press
"Save relay URL". The page then retries a blocked download through the worker.

You can also create a Worker in the Cloudflare dashboard and paste
`worker.js` into its editor. Cloudflare's own minimal example is
https://developers.cloudflare.com/workers/examples/cors-header-proxy/ and
has a "Deploy to Cloudflare" button.

The worker only accepts GET requests and only GitHub release download URLs
(plus the GitHub-hosted redirect target). It is not a general proxy.

Test it after deploy:

```sh
curl -sIL -H 'Origin: https://example.com' \
  'https://<your-worker>.workers.dev/?url=https%3A%2F%2Fgithub.com%2FTsFreddie%2FTUMBLED%2Freleases%2Fdownload%2Fv2.00-alpha2%2FTUMBLED_SC.zip' \
  | grep -i access-control-allow-origin
```
