export default {
  async fetch(request, env) {
    if (request.method !== "GET" && request.method !== "HEAD")
      return new Response(null, { status: 405, headers: { Allow: "GET, HEAD" } });
    if (new URL(request.url).pathname === "/setup") return env.ASSETS.fetch(request);
    return new Response("Not found\n", { status: 404 });
  },
};
