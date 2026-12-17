#!/usr/bin/env node
/** 本地静态服务器：仅服务 tools/world-map-studio 目录，无第三方依赖。 */
import http from "node:http";
import { createReadStream } from "node:fs";
import { stat, realpath } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const portArg = args.find((arg) => arg.startsWith("--port="));
const requestedPort = Number(portArg?.split("=")[1] || process.env.PORT || 8765);
const host = process.env.HOST || "127.0.0.1";

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".svg": "image/svg+xml",
  ".ico": "image/x-icon",
};

function sendText(res, status, message) {
  res.writeHead(status, { "Content-Type": "text/plain; charset=utf-8", "Cache-Control": "no-store" });
  res.end(message);
}

const server = http.createServer(async (req, res) => {
  try {
    const url = new URL(req.url, `http://${req.headers.host || host}`);
    if (!["GET", "HEAD"].includes(req.method)) {
      res.writeHead(405, { Allow: "GET, HEAD" });
      res.end();
      return;
    }
    let pathname = decodeURIComponent(url.pathname);
    if (pathname === "/") pathname = "/index.html";
    const resolved = path.resolve(ROOT, `.${pathname}`);
    if (resolved !== ROOT && !resolved.startsWith(`${ROOT}${path.sep}`)) {
      sendText(res, 403, "Forbidden");
      return;
    }
    const realRoot = await realpath(ROOT);
    let filePath = resolved;
    try {
      filePath = await realpath(resolved);
    } catch {
      sendText(res, 404, "Not found");
      return;
    }
    if (filePath !== realRoot && !filePath.startsWith(`${realRoot}${path.sep}`)) {
      sendText(res, 403, "Forbidden");
      return;
    }
    const info = await stat(filePath);
    if (!info.isFile()) {
      sendText(res, 404, "Not found");
      return;
    }
    res.writeHead(200, {
      "Content-Type": MIME[path.extname(filePath).toLowerCase()] || "application/octet-stream",
      "Content-Length": info.size,
      "Cache-Control": "no-cache",
      "X-Content-Type-Options": "nosniff",
      "Referrer-Policy": "no-referrer",
    });
    if (req.method === "HEAD") {
      res.end();
      return;
    }
    createReadStream(filePath).on("error", () => res.destroy()).pipe(res);
  } catch (error) {
    sendText(res, 500, `Server error: ${error.message}`);
  }
});

function listen(port, attempts = 0) {
  server.once("error", (error) => {
    if (error.code === "EADDRINUSE" && attempts < 20 && !portArg) {
      listen(port + 1, attempts + 1);
    } else {
      console.error(`启动失败：${error.message}`);
      process.exitCode = 1;
    }
  });
  server.listen(port, host, () => {
    const address = server.address();
    const actualPort = typeof address === "object" && address ? address.port : port;
    console.log("");
    console.log("  星尘 · 世界地图生成器");
    console.log(`  访问地址：http://${host}:${actualPort}/`);
    console.log(`  静态目录：${ROOT}`);
    console.log("  仅监听本机；按 Ctrl+C 停止。");
    console.log("");
  });
}

listen(Number.isFinite(requestedPort) ? requestedPort : 8765);
