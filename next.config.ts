import type { NextConfig } from "next";

const tileUrl = process.env.NEXT_PUBLIC_TILE_URL;
const tileHosts = [
  "https://tile.openstreetmap.org",
  ...(tileUrl
    ? ["a", "b", "c"].map(
        (s) =>
          new URL(tileUrl.replace("{s}", s).replace(/\{[^}]*\}/g, "0")).origin,
      )
    : []),
];
const tiles = [...new Set(tileHosts)].join(" ");

const csp = [
  "default-src 'self'",
  "script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'",
  "style-src 'self' 'unsafe-inline'",
  `img-src 'self' data: ${tiles}`,
  // MapLibre fetches raster tiles, so tile hosts need connect-src too.
  `connect-src 'self' ${tiles}`,
  "frame-ancestors 'none'",
  "base-uri 'self'",
  "form-action 'self'",
].join("; ");

const baseHeaders = [
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
  {
    key: "Permissions-Policy",
    value: "camera=(), microphone=(), geolocation=()",
  },
];

const nextConfig: NextConfig = {
  cacheComponents: true,
  partialPrefetching: true,
  outputFileTracingIncludes: {
    "/api/plan": [
      "./public/replays/*/mission.json",
      "./public/replays/*/telemetry.jsonl",
      "./public/sites/*/*.json",
      "./src/lib/engine/pkg/droneos_engine_wasm_bg.wasm",
    ],
  },
  async headers() {
    const headers =
      process.env.NODE_ENV === "production"
        ? [...baseHeaders, { key: "Content-Security-Policy", value: csp }]
        : baseHeaders;
    return [{ source: "/:path*", headers }];
  },
};

export default nextConfig;
