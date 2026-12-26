export default {
  async fetch(request, env) {
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response(null, { status: 405, headers: { Allow: "GET, HEAD" } });
    }

    const { pathname } = new URL(request.url);
    if (pathname === "/setup") {
      return env.ASSETS.fetch(request);
    }
    if (!/^\/(install|repos)\/[A-Za-z0-9._+~/-]+$/.test(pathname)) {
      return new Response("Not found\n", { status: 404 });
    }
    if (!env.DISTRIBUTION) {
      return new Response("Bwliss packages have not been published yet.\n", { status: 503 });
    }

    const key = pathname.slice(1);
    const range = request.headers.has("Range") ? request.headers : undefined;
    const object = request.method === "HEAD"
      ? await env.DISTRIBUTION.head(key)
      : await env.DISTRIBUTION.get(key, { range });
    if (!object) {
      return new Response("Not found\n", { status: 404 });
    }

    const headers = new Headers();
    object.writeHttpMetadata(headers);
    headers.set("ETag", object.httpEtag);
    headers.set("Accept-Ranges", "bytes");
    headers.set("Content-Length", String(object.size));
    if (range && object.range?.offset !== undefined && object.range?.length !== undefined) {
      const { offset, length } = object.range;
      headers.set("Content-Range", `bytes ${offset}-${offset + length - 1}/${object.size}`);
      headers.set("Content-Length", String(length));
      return new Response(object.body, { status: 206, headers });
    }
    return new Response(object.body ?? null, { headers });
  },
};
