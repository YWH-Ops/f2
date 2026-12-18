import { WORLD_SIZE, RESOURCE_TYPES, widOf, cellTransformAt } from "./core.mjs";

export const TILE_W = 200;
export const TILE_H = 100;

/**
 * 原版像素锚点转 Canvas 屏幕矩形。PNG 拆图时已还原为正向 400×200 画布，
 * 禁止再次 Y 翻转。anchorPixel 为左上角原点的 [中心X, 底边Y]；
 * manifest 的 Cocos [0.5,0] 只是节点默认值，仅用于无像素锚点时的回退。
 */
export function resourceDrawRect(box, meta = {}) {
  const sourceW = meta.width || 400;
  const sourceH = meta.height || 200;
  const scale = (box.w / TILE_W) * (meta.worldScale ?? 0.5);
  const w = sourceW * scale;
  const h = sourceH * scale;
  const pixelAnchor = Array.isArray(meta.anchorPixel) ? meta.anchorPixel : null;
  const ax = pixelAnchor ? pixelAnchor[0] : sourceW * (meta.anchorCocos?.[0] ?? 0.5);
  const ay = pixelAnchor ? pixelAnchor[1] : sourceH * (1 - (meta.anchorCocos?.[1] ?? 0));
  return {
    x: box.x + box.w / 2 - ax * scale,
    y: box.bottom - ay * scale,
    w,
    h,
    flipY: false,
  };
}

export function shouldDrawStateBorderDecor(stateId, neighborStateId, currentStateId, selectedStateIds = [], availability = {}) {
  // 同一段共享边同时记录在两州。先排除关闭/清空素材的一侧；
  // 否则当前编辑州优先，只选中一侧时使用该侧，都未选/都选中则按 ID 去重。
  const stateAvailable = availability.stateAvailable !== false;
  const neighborAvailable = availability.neighborAvailable !== false;
  if (!stateAvailable) return false;
  if (!neighborAvailable) return true;
  if (stateId === currentStateId) return true;
  if (neighborStateId === currentStateId) return false;
  const selected = selectedStateIds instanceof Set ? selectedStateIds : new Set(selectedStateIds);
  const here = selected.has(stateId);
  const neighbor = selected.has(neighborStateId);
  if (here !== neighbor) return here;
  return stateId < neighborStateId;
}

const COLORS = {
  sea: "#0b1118",
  seaGrid: "#142331",
  grid: "rgba(235,222,184,.08)",
  road: "#c4a36c",
  river: "#4c9cb7",
  mountain: "#8d887a",
  text: "#f4efe3",
};

function clamp(v, min, max) {
  return Math.max(min, Math.min(max, v));
}

function hash2(x, y, seed = 1) {
  let h = Math.imul(x, 374761393) + Math.imul(y, 668265263) + Math.imul(seed, 1442695041);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

function assetColor(asset, fallback, index = 0) {
  return asset?.colors?.[index] || fallback;
}

const RESOURCE_STYLE = {
  1: { name: "木材", c1: "#355632", c2: "#78954e", ink: "#d9edb0", icon: "wood" },
  2: { name: "石料", c1: "#555650", c2: "#a29b88", ink: "#f0eadb", icon: "stone" },
  3: { name: "铁矿", c1: "#59443e", c2: "#aa7963", ink: "#f3d5c3", icon: "iron" },
  4: { name: "粮食", c1: "#746027", c2: "#d0b653", ink: "#fff0a8", icon: "food" },
};

function resourceOf(state, typeIndex) {
  return Number(state?.landTypes?.[typeIndex]?.resource) || 1;
}

function drawResourceIcon(ctx, kind, x, y, size, color) {
  ctx.save();
  ctx.translate(x, y);
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = Math.max(1, size * 0.09);
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  if (kind === "wood") {
    ctx.rotate(-0.55);
    ctx.beginPath();
    ctx.roundRect(-size * 0.34, -size * 0.12, size * 0.68, size * 0.24, size * 0.1);
    ctx.stroke();
    ctx.beginPath();
    ctx.ellipse(size * 0.31, 0, size * 0.08, size * 0.12, 0, 0, Math.PI * 2);
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(-size * 0.15, -size * 0.08);
    ctx.lineTo(size * 0.12, -size * 0.08);
    ctx.stroke();
  } else if (kind === "stone") {
    ctx.beginPath();
    ctx.moveTo(-size * 0.34, size * 0.22);
    ctx.lineTo(-size * 0.23, -size * 0.15);
    ctx.lineTo(size * 0.04, -size * 0.32);
    ctx.lineTo(size * 0.31, -size * 0.08);
    ctx.lineTo(size * 0.36, size * 0.22);
    ctx.closePath();
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(-size * 0.23, -size * 0.15);
    ctx.lineTo(size * 0.04, size * 0.02);
    ctx.lineTo(size * 0.31, -size * 0.08);
    ctx.moveTo(size * 0.04, size * 0.02);
    ctx.lineTo(size * 0.02, size * 0.22);
    ctx.stroke();
  } else if (kind === "iron") {
    ctx.beginPath();
    ctx.moveTo(-size * 0.30, size * 0.28);
    ctx.lineTo(-size * 0.10, -size * 0.28);
    ctx.lineTo(size * 0.26, -size * 0.18);
    ctx.lineTo(size * 0.32, size * 0.16);
    ctx.closePath();
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(-size * 0.10, -size * 0.28);
    ctx.lineTo(size * 0.04, size * 0.02);
    ctx.lineTo(size * 0.32, size * 0.16);
    ctx.moveTo(size * 0.04, size * 0.02);
    ctx.lineTo(-size * 0.30, size * 0.28);
    ctx.stroke();
  } else {
    for (const offset of [-0.20, 0, 0.20]) {
      ctx.beginPath();
      ctx.moveTo(offset * size, size * 0.30);
      ctx.lineTo(offset * size, -size * 0.25);
      ctx.stroke();
      for (const side of [-1, 1]) {
        ctx.beginPath();
        ctx.ellipse(offset * size + side * size * 0.09, -size * (0.08 + Math.abs(offset) * 0.3), size * 0.10, size * 0.045, side * -0.65, 0, Math.PI * 2);
        ctx.fill();
      }
    }
  }
  ctx.restore();
}

function makeResourcePlaceholder(resource, level, size = 160) {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d");
  const style = RESOURCE_STYLE[resource] || RESOURCE_STYLE[1];
  const gradient = ctx.createLinearGradient(0, 0, size, size);
  gradient.addColorStop(0, style.c2);
  gradient.addColorStop(0.52, style.c1);
  gradient.addColorStop(1, "#202722");
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, size, size);
  ctx.strokeStyle = "rgba(255,255,255,.12)";
  ctx.lineWidth = 3;
  for (let i = -size; i < size * 2; i += size / 5) {
    ctx.beginPath();
    ctx.moveTo(i, 0);
    ctx.lineTo(i + size, size);
    ctx.stroke();
  }
  ctx.fillStyle = "rgba(10,15,14,.38)";
  ctx.fillRect(0, size * 0.68, size, size * 0.32);
  drawResourceIcon(ctx, style.icon, size * 0.5, size * 0.43, size * 0.48, style.ink);
  ctx.font = `700 ${Math.round(size * 0.14)}px "Noto Sans SC", sans-serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillStyle = style.ink;
  ctx.fillText(style.name, size * 0.5, size * 0.80);
  if (level) {
    const r = size * 0.13;
    const x = size * 0.82, y = size * 0.18;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, Math.PI * 2);
    ctx.fillStyle = "#151a18";
    ctx.fill();
    ctx.strokeStyle = "#f0d28a";
    ctx.lineWidth = Math.max(2, size * 0.018);
    ctx.stroke();
    ctx.font = `700 ${Math.round(size * 0.15)}px ui-monospace, monospace`;
    ctx.fillStyle = "#ffe3a0";
    ctx.fillText(String(level), x, y + 1);
  }
  return canvas;
}

function roundRect(ctx, x, y, w, h, r) {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, radius);
}

export class MapPreview {
  constructor(canvas, options = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.result = null;
    this.assets = new Map();
    this.images = new Map();
    this.imagePromises = new Map();
    this.missingImages = new Set();
    this.placeholderImages = new Map();
    this.resourceAtlas = new Map();
    this.atlasPending = new Set();
    this.resourceCellKeys = null;
    this.resourceFocus = false;
    this.mode = "iso";
    this.camera = { x: 0, y: 0, zoom: 1 };
    this.width = 800;
    this.height = 600;
    this.dpr = 1;
    this.selectedStateId = null;
    this.selectedStateIds = new Set();
    this.hover = null;
    this.show = { labels: true, roads: true, barriers: true, cities: true, textures: true, diamondBorders: true };
    this.onSelectState = options.onSelectState || (() => {});
    this.onSelectCell = options.onSelectCell || (() => {});
    this.lastPickedCell = null;
    this.onRegionSelected = options.onRegionSelected || (() => {});
    this.selectedCell = null;
    this.selectionRect = null;
    this.toolMode = "pan";
    this.regionDrag = null;
    this.cellTransforms = null;
    this.onHover = options.onHover || (() => {});
    this.onReady = options.onReady || (() => {});
    this.drag = null;
    this.lastPointer = null;
    this.resizeObserver = new ResizeObserver(() => this.resize());
    this.resizeObserver.observe(canvas.parentElement);
    this.bindEvents();
    this.resize();
  }

  setData(result, assets = []) {
    this.result = result;
    this.cellTransforms = result?.project?.cellTransforms || this.cellTransforms;
    this.selectedCell = null;
    this.selectionRect = null;
    this.resourceCellKeys = Array.isArray(result?.resourceNodes)
      ? new Set(result.resourceNodes.map((n) => n.y * WORLD_SIZE + n.x))
      : null;
    this.assets = new Map(assets.map((a) => [a.id, a]));
    this.resourceAtlas.clear();
    this.atlasPending.clear();
    this.loadImages(assets);
    this.fit();
    this.draw();
  }

  setAssets(assets = []) {
    this.assets = new Map(assets.map((a) => [a.id, a]));
    this.resourceAtlas.clear();
    this.atlasPending.clear();
    this.loadImages(assets);
    this.draw();
  }

  setSelectedState(id) {
    this.selectedStateId = id;
    this.draw();
  }

  setSelectedStates(ids = []) {
    this.selectedStateIds = new Set(ids);
    this.draw();
  }

  setShow(key, value) {
    this.show[key] = value;
    this.draw();
  }

  setCellTransforms(transforms) {
    this.cellTransforms = transforms;
    this.transformCache = new Map();
    this.resourceAtlas.clear();
    this.draw();
  }

  setToolMode(mode) {
    this.toolMode = mode === "region" ? "region" : "pan";
    this.canvas.classList.toggle("region-selecting", this.toolMode === "region");
    this.canvas.style.cursor = this.toolMode === "region" ? "crosshair" : "";
    if (this.toolMode === "pan") this.selectionRect = null;
    this.draw();
  }

  setSelectedCell(cell) {
    this.selectedCell = cell ? { x: cell.x, y: cell.y, stateId: cell.state?.id } : null;
    this.draw();
  }

  setSelectionRect(rect) {
    this.selectionRect = rect;
    this.draw();
  }

  transformForCell(cell, layer) {
    const cacheKey = `${layer}:${cell.x}:${cell.y}:${cell.state?.id || ""}`;
    if (!this.transformCache) this.transformCache = new Map();
    if (this.transformCache.has(cacheKey)) return this.transformCache.get(cacheKey);
    const source = this.cellTransforms || this.result?.project?.cellTransforms;
    const transform = cellTransformAt(source, cell.x, cell.y, cell.state?.id, layer);
    this.transformCache.set(cacheKey, transform);
    return transform;
  }

  applyCellTransform(ctx, box, transform) {
    if (!transform || transform.identity) return;
    const cx = box.x + box.w / 2;
    const cy = box.y + box.h / 2;
    this.applyTransformAround(ctx, cx, cy, transform);
  }

  applyTransformAround(ctx, originX, originY, transform) {
    if (!transform || transform.identity) return;
    ctx.translate(originX, originY);
    ctx.transform(transform.a, transform.b, transform.c, transform.d, 0, 0);
    ctx.translate(-originX, -originY);
  }

  setMode(mode) {
    this.mode = mode;
    this.fit();
  }

  loadImages(assets) {
    const pending = assets.filter((a) => (a.dataUrl || a.src) && !this.images.has(a.id) && !this.imagePromises.has(a.id)).map((a) => {
      const promise = (async () => {
        try {
          const image = new Image();
          image.src = a.dataUrl || a.src;
          await image.decode();
          this.images.set(a.id, image);
          this.missingImages.delete(a.id);
          this.resourceAtlas.clear();
        } catch {
          this.missingImages.add(a.id);
        } finally {
          this.imagePromises.delete(a.id);
        }
      })();
      this.imagePromises.set(a.id, promise);
      return promise;
    });
    const all = Promise.all(pending).then(() => this.draw());
    this.imageReady = Promise.all([...this.imagePromises.values()]);
    return all;
  }

  async waitForImages() {
    while (this.imagePromises.size) {
      await Promise.all([...this.imagePromises.values()]);
    }
  }

  imageFor(assetId, resource = 1, level = 1) {
    if (assetId && this.images.has(assetId)) return this.images.get(assetId);
    const key = `${resource}:${level}`;
    if (!this.placeholderImages.has(key)) this.placeholderImages.set(key, makeResourcePlaceholder(resource, level));
    return this.placeholderImages.get(key);
  }

  resourceStyle(resource) {
    return RESOURCE_STYLE[resource] || RESOURCE_STYLE[1];
  }

  assetForId(assetId) {
    return this.assets.get(assetId) || null;
  }

  drawWorldResource(ctx, asset, image, box, camera, alpha = 1, transform = null) {
    const meta = { ...asset, width: asset?.width || image.width, height: asset?.height || image.height };
    const rect = resourceDrawRect(box, meta);
    const scale = (box.w / TILE_W) * (meta.worldScale ?? 0.5);
    const ax = Array.isArray(meta.anchorPixel) ? meta.anchorPixel[0] : meta.width * (meta.anchorCocos?.[0] ?? 0.5);
    const ay = Array.isArray(meta.anchorPixel) ? meta.anchorPixel[1] : meta.height * (1 - (meta.anchorCocos?.[1] ?? 0));
    ctx.save();
    ctx.globalAlpha = alpha;
    // 默认保持 PNG 正向；只有用户对该格/区域显式设置时才围绕真实锚点旋转或翻转。
    this.applyTransformAround(ctx, rect.x + ax * scale, rect.y + ay * scale, transform);
    ctx.drawImage(image, rect.x, rect.y, rect.w, rect.h);
    ctx.restore();
  }

  atlasTileFor(asset, image, resource, level) {
    const key = `${asset?.id || `builtin:${resource}`}:${level}`;
    if (this.atlasPending.has(key)) return this.placeholderImages.get(`${resource}:${level}`);
    if (this.resourceAtlas.has(`tile:${key}`)) return this.resourceAtlas.get(`tile:${key}`);
    const size = 128;
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d");
    if (asset?.id?.startsWith("v52:") && image) {
      const rect = asset.sourceColorRect;
      if (rect?.length === 4) {
        const [x, y, w, h] = rect;
        const scale = Math.min(size / w, size / h);
        ctx.drawImage(image, x, y, w, h, (size - w * scale) / 2, (size - h * scale) / 2, w * scale, h * scale);
      } else {
        const scale = Math.min(size / image.width, size / image.height);
        ctx.drawImage(image, (size - image.width * scale) / 2, (size - image.height * scale) / 2, image.width * scale, image.height * scale);
      }
    } else {
      return this.imageFor(asset?.id, resource, level);
    }
    this.resourceAtlas.set(`tile:${key}`, canvas);
    return canvas;
  }

  resize() {
    const rect = this.canvas.parentElement.getBoundingClientRect();
    this.width = Math.max(320, rect.width);
    this.height = Math.max(320, rect.height);
    this.dpr = Math.min(2, window.devicePixelRatio || 1);
    this.canvas.width = Math.round(this.width * this.dpr);
    this.canvas.height = Math.round(this.height * this.dpr);
    this.canvas.style.width = `${this.width}px`;
    this.canvas.style.height = `${this.height}px`;
    if (!this.initialized && this.result) {
      this.initialized = true;
      this.fit();
    }
    this.draw();
  }

  project(x, y, camera = this.camera) {
    if (this.mode === "flat") {
      return { x: x * camera.zoom + camera.x, y: y * camera.zoom + camera.y };
    }
    return {
      x: (x - y) * (TILE_W / 2) * camera.zoom + camera.x,
      y: (x + y) * (TILE_H / 2) * camera.zoom + camera.y,
    };
  }

  unproject(screen, camera = this.camera) {
    const dx = (screen.x - camera.x) / camera.zoom;
    const dy = (screen.y - camera.y) / camera.zoom;
    if (this.mode === "flat") return { x: dx, y: dy };
    const fx = (dy / (TILE_H / 2) + dx / (TILE_W / 2)) * 0.5;
    const fy = (dy / (TILE_H / 2) - dx / (TILE_W / 2)) * 0.5;
    return { x: fx, y: fy };
  }

  mapBounds() {
    const pts = [];
    const unitCamera = { x: 0, y: 0, zoom: 1 };
    // 州域铺满完整 1250×1250 方形；等距投影后外轮廓就是完整菱形。
    for (const [x, y] of [[0, 0], [WORLD_SIZE, 0], [WORLD_SIZE, WORLD_SIZE], [0, WORLD_SIZE]]) {
      pts.push(this.project(x, y, unitCamera));
    }
    return {
      minX: Math.min(...pts.map((p) => p.x)),
      maxX: Math.max(...pts.map((p) => p.x)),
      minY: Math.min(...pts.map((p) => p.y)),
      maxY: Math.max(...pts.map((p) => p.y)),
    };
  }

  fit(padding = 54, size = null) {
    this.resourceFocus = false;
    const width = size?.width || this.width;
    const height = size?.height || this.height;
    const b = this.mapBounds();
    const bw = Math.max(1, b.maxX - b.minX);
    const bh = Math.max(1, b.maxY - b.minY);
    const zoom = Math.min((width - padding * 2) / bw, (height - padding * 2 - 24) / bh);
    this.camera.zoom = Math.max(0.0005, zoom);
    this.camera.x = width / 2 - ((b.minX + b.maxX) / 2) * zoom;
    this.camera.y = height / 2 - ((b.minY + b.maxY) / 2) * zoom + 8;
    this.draw();
  }

  focusStateResources(stateId = this.selectedStateId) {
    const state = this.result?.states.find((s) => s.id === stateId && s.enabled);
    if (!state) return false;
    if (this.mode !== "iso") this.setMode("iso");
    this.resourceFocus = true;
    this.show.textures = true;
    this.show.labels = false;
    this.show.roads = false;
    this.show.cities = false;
    this.show.barriers = true;
    const result = this.result;
    const nodes = (result.resourceNodes || []).filter((n) => n.stateId === state.id && n.level >= 2);
    let best = { score: -1, x: Math.round(state.anchor.x), y: Math.round(state.anchor.y) };
    // 直接从实际资源点搜索，不要求整块取景框都在州内（外围州常为狭长楔形）。
    for (const node of nodes) {
      let nearby = 0;
      const resources = new Set();
      const levels = new Set();
      for (const other of nodes) {
        if (Math.abs(other.x - node.x) > 34 || Math.abs(other.y - node.y) > 34) continue;
        nearby++;
        resources.add(other.resource);
        levels.add(other.level);
      }
      const score = nearby * 10 + resources.size * 80 + levels.size * 24;
      if (score > best.score) best = { score, x: node.x, y: node.y };
    }
    const center = this.project(best.x, best.y, { x: 0, y: 0, zoom: 1 });
    const zoom = clamp(Math.min(this.width / 1050, this.height / 650), 0.20, 0.52);
    this.camera.zoom = zoom;
    this.camera.x = this.width / 2 - center.x * zoom;
    this.camera.y = this.height / 2 - center.y * zoom;
    this.draw();
    return { x: best.x, y: best.y, zoom };
  }

  zoomAt(factor, center = null) {
    const c = center || { x: this.width / 2, y: this.height / 2 };
    const before = this.unproject(c);
    this.camera.zoom = clamp(this.camera.zoom * factor, 0.002, 1.6);
    const after = this.project(before.x, before.y);
    this.camera.x += c.x - after.x;
    this.camera.y += c.y - after.y;
    this.draw();
  }

  screenToWorld(screen) {
    return this.unproject(screen);
  }

  pick(screen) {
    if (!this.result) return null;
    for (const item of [...this.result.cities, ...this.result.gates]) {
      const p = this.project(item.x, item.y);
      if (Math.hypot(p.x - screen.x, p.y - screen.y) <= 16) {
        return { ...this.pickCellAt(item.x, item.y), kind: item.kind === "gate" ? "gate" : "city", item, x: item.x, y: item.y, stateId: item.stateId };
      }
    }
    const world = this.unproject(screen);
    return this.pickCellAt(Math.floor(world.x), Math.floor(world.y));
  }

  pickCellAt(x, y) {
    if (!this.result || x < 0 || y < 0 || x >= WORLD_SIZE || y >= WORLD_SIZE) return null;
    const idx = y * WORLD_SIZE + x;
    const stateIndex = this.result.stateByCell[idx];
    const state = stateIndex >= 0 ? this.result.states[stateIndex] : null;
    const typeIndex = this.result.typeByCell[idx];
    const level = this.result.levelByCell[idx];
    const type = state?.landTypes?.[typeIndex];
    return {
      kind: "cell",
      x,
      y,
      wid: widOf(x, y),
      state,
      stateId: state?.id || null,
      layerId: state?.layerId || null,
      feature: this.result.featureByCell[idx],
      typeIndex,
      typeId: type?.id || null,
      level,
      resource: Number(type?.resource) || null,
      landName: type?.name || null,
      assetId: state ? this.findLevelAsset(state, typeIndex, level) : null,
      propertyLayer: Number(level) === 1 ? "base" : "resource",
    };
  }

  bindEvents() {
    this.canvas.addEventListener("pointerdown", (event) => {
      if (event.button !== 0) return;
      this.canvas.setPointerCapture(event.pointerId);
      const rect = this.canvas.getBoundingClientRect();
      const screen = { x: event.clientX - rect.left, y: event.clientY - rect.top };
      if (this.toolMode === "region") {
        const world = this.unproject(screen);
        this.regionDrag = { start: world, current: world };
        this.drag = null;
      } else {
        this.drag = { start: { x: event.clientX, y: event.clientY }, camera: { ...this.camera }, moved: 0 };
      }
    });
    this.canvas.addEventListener("pointermove", (event) => {
      const rect = this.canvas.getBoundingClientRect();
      const screen = { x: event.clientX - rect.left, y: event.clientY - rect.top };
      this.lastPointer = screen;
      if (this.regionDrag) {
        this.regionDrag.current = this.unproject(screen);
        const a = this.regionDrag.start;
        const b = this.regionDrag.current;
        this.selectionRect = {
          x0: Math.min(a.x, b.x), y0: Math.min(a.y, b.y),
          x1: Math.max(a.x, b.x), y1: Math.max(a.y, b.y),
        };
        this.draw();
        return;
      }
      if (this.drag) {
        const dx = screen.x - (this.drag.start.x - rect.left);
        const dy = screen.y - (this.drag.start.y - rect.top);
        this.drag.moved = Math.max(this.drag.moved, Math.abs(dx) + Math.abs(dy));
        this.camera.x = this.drag.camera.x + dx;
        this.camera.y = this.drag.camera.y + dy;
        this.draw();
      }
      const picked = this.pick(screen);
      this.hover = picked;
      this.onHover(picked);
      if (!this.drag) this.draw();
    });
    this.canvas.addEventListener("pointerup", (event) => {
      const rect = this.canvas.getBoundingClientRect();
      const screen = { x: event.clientX - rect.left, y: event.clientY - rect.top };
      if (this.regionDrag) {
        const a = this.regionDrag.start;
        const b = this.unproject(screen);
        const x0 = Math.max(0, Math.min(WORLD_SIZE - 1, Math.floor(Math.min(a.x, b.x))));
        const y0 = Math.max(0, Math.min(WORLD_SIZE - 1, Math.floor(Math.min(a.y, b.y))));
        const x1 = Math.max(0, Math.min(WORLD_SIZE - 1, Math.floor(Math.max(a.x, b.x))));
        const y1 = Math.max(0, Math.min(WORLD_SIZE - 1, Math.floor(Math.max(a.y, b.y))));
        this.regionDrag = null;
        this.selectionRect = { x0, y0, x1, y1 };
        if (x0 === x1 && y0 === y1) this.onSelectCell(this.pick(screen));
        this.onRegionSelected(this.selectionRect);
        this.draw();
        return;
      }
      if (this.drag && this.drag.moved < 7) {
        const picked = this.pick(screen);
        if (picked?.state) {
          this.selectedCell = { x: picked.x, y: picked.y, stateId: picked.state?.id || picked.stateId };
          if (picked.kind === "city" || picked.kind === "gate") this.onSelectState(picked.item.stateId, { preserveCell: true });
          else this.onSelectState(picked.state.id, { preserveCell: true });
          this.onSelectCell(picked);
        }
        this.draw();
      }
      this.drag = null;
    });
    this.canvas.addEventListener("pointerleave", () => {
      if (!this.drag) {
        this.hover = null;
        this.onHover(null);
        this.draw();
      }
    });
    this.canvas.addEventListener("wheel", (event) => {
      event.preventDefault();
      const rect = this.canvas.getBoundingClientRect();
      this.zoomAt(event.deltaY < 0 ? 1.16 : 1 / 1.16, { x: event.clientX - rect.left, y: event.clientY - rect.top });
    }, { passive: false });
  }

  draw() {
    if (!this.ctx) return;
    const ctx = this.ctx;
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    this.renderScene(ctx, this.width, this.height, this.camera, { exportMode: false, pixelRatio: this.dpr });
  }

  statePath(ctx, state, camera) {
    if (!state.polygon?.length) return;
    ctx.beginPath();
    state.polygon.forEach((p, i) => {
      const s = this.project(p.x, p.y, camera);
      if (i === 0) ctx.moveTo(s.x, s.y);
      else ctx.lineTo(s.x, s.y);
    });
    ctx.closePath();
  }

  cellPath(ctx, x, y, camera) {
    const p = this.project(x, y, camera);
    if (this.mode === "flat") {
      const w = camera.zoom;
      ctx.rect(p.x, p.y, w + 0.35, w + 0.35);
      return { x: p.x, y: p.y, w, h: w, bottom: p.y + w };
    }
    const hw = TILE_W * 0.5 * camera.zoom;
    const hh = TILE_H * 0.5 * camera.zoom;
    ctx.moveTo(p.x, p.y);
    ctx.lineTo(p.x + hw, p.y + hh);
    ctx.lineTo(p.x, p.y + hh * 2);
    ctx.lineTo(p.x - hw, p.y + hh);
    ctx.closePath();
    return { x: p.x - hw, y: p.y, w: hw * 2, h: hh * 2, bottom: p.y + hh * 2, top: p.y };
  }

  visibleCellBounds(camera, width, height) {
    const corners = [
      this.unproject({ x: 0, y: 0 }, camera),
      this.unproject({ x: width, y: 0 }, camera),
      this.unproject({ x: 0, y: height }, camera),
      this.unproject({ x: width, y: height }, camera),
    ];
    return {
      minX: clamp(Math.floor(Math.min(...corners.map((p) => p.x))) - 2, 0, WORLD_SIZE - 1),
      maxX: clamp(Math.ceil(Math.max(...corners.map((p) => p.x))) + 2, 0, WORLD_SIZE - 1),
      minY: clamp(Math.floor(Math.min(...corners.map((p) => p.y))) - 2, 0, WORLD_SIZE - 1),
      maxY: clamp(Math.ceil(Math.max(...corners.map((p) => p.y))) + 2, 0, WORLD_SIZE - 1),
    };
  }

  drawSeaAndWorld(ctx, width, height, camera) {
    ctx.fillStyle = COLORS.sea;
    ctx.fillRect(0, 0, width, height);
    const corners = [[0, 0], [WORLD_SIZE, 0], [WORLD_SIZE, WORLD_SIZE], [0, WORLD_SIZE]];
    ctx.beginPath();
    corners.forEach(([x, y], i) => {
      const p = this.project(x, y, camera);
      if (i === 0) ctx.moveTo(p.x, p.y);
      else ctx.lineTo(p.x, p.y);
    });
    ctx.closePath();
    const gradient = ctx.createLinearGradient(0, 0, 0, height);
    gradient.addColorStop(0, "#17242d");
    gradient.addColorStop(1, "#0a1118");
    ctx.fillStyle = gradient;
    ctx.fill();
    ctx.strokeStyle = "rgba(102,143,157,.25)";
    ctx.lineWidth = 1;
    ctx.stroke();

    if (camera.zoom > 0.025) {
      const b = this.visibleCellBounds(camera, width, height);
      ctx.beginPath();
      for (let x = Math.floor(b.minX / 25) * 25; x <= b.maxX; x += 25) {
        const a = this.project(x, b.minY, camera);
        const c = this.project(x, b.maxY, camera);
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(c.x, c.y);
      }
      for (let y = Math.floor(b.minY / 25) * 25; y <= b.maxY; y += 25) {
        const a = this.project(b.minX, y, camera);
        const c = this.project(b.maxX, y, camera);
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(c.x, c.y);
      }
      ctx.strokeStyle = COLORS.grid;
      ctx.lineWidth = 1;
      ctx.stroke();
    }
  }

  drawStates(ctx, camera, exportMode, showEditing = true) {
    const states = this.result.states;
    for (const state of states) {
      if (!state.enabled) continue;
      this.statePath(ctx, state, camera);
      ctx.fillStyle = this.show.textures
        ? assetColor(this.assetForId(state.firstAsset), state.color, 1)
        : state.color;
      ctx.globalAlpha = this.show.textures ? 1 : this.resourceFocus ? 0.22 : state.id === this.selectedStateId ? 1 : 0.88;
      ctx.fill();
      ctx.globalAlpha = 1;
      const selected = state.id === this.selectedStateId || this.selectedStateIds?.has(state.id);
      const hasBorderArt = state.borderEnabled !== false && state.borderAssets?.length && this.show.textures;
      if (this.show.diamondBorders) {
        // 包括选中州高亮在内的菱形细线统一由开关控制；三级山河是独立路径。
        ctx.strokeStyle = selected
          ? "#f2d28b"
          : hasBorderArt
            ? "rgba(226,211,172,.12)"
            : state.boundaryModel === "natural" ? "rgba(226,211,172,.38)" : "rgba(226,211,172,.30)";
        ctx.lineWidth = selected ? 2 : hasBorderArt ? 0.7 : state.boundaryModel === "natural" ? 1.15 : 1;
        ctx.lineJoin = state.boundaryModel === "natural" ? "round" : "miter";
        ctx.stroke();
      }
    }

    // 地格屏幕宽度足够时逐格绘制；全图/缩略图使用州域资源混合纹理，避免只画底色。
    const cellScreenWidth = TILE_W * camera.zoom;
    if (this.show.textures && cellScreenWidth >= 7) {
      this.drawCells(ctx, camera);
    } else if (this.show.textures && camera.zoom > 0.0005) {
      this.drawStateTextureWash(ctx, states, camera);
      this.drawOrientationOverlays(ctx, camera, !!exportMode, showEditing);
    }
    if (this.show.textures && cellScreenWidth < 7) this.drawBorderDecor(ctx, camera);
  }

  buildStateAtlas(state) {
    // 数据坐标纹理只承载地表与资源分布色点，不再把建筑/树木缩略图拉伸到
    // (x,y) 轴对齐矩形后经等距变换，避免资源图看起来被旋转或倒置。
    const size = 256;
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d");
    const result = this.result;
    const { minX, minY, maxX, maxY } = state.bbox;
    const spanX = Math.max(1, maxX - minX + 1);
    const spanY = Math.max(1, maxY - minY + 1);
    const step = 3;
    for (let y = minY; y <= maxY; y += step) {
      for (let x = minX; x <= maxX; x += step) {
        const idx = y * WORLD_SIZE + x;
        if (result.stateByCell[idx] !== state.stateIndex) continue;
        const typeIndex = result.typeByCell[idx];
        const level = result.levelByCell[idx];
        const type = state.landTypes?.[typeIndex];
        const resource = Number(type?.resource) || 1;
        const style = this.resourceStyle(resource);
        const u = (x - minX) * size / spanX;
        const v = (y - minY) * size / spanY;
        if (level >= 2 && (!this.resourceCellKeys || this.resourceCellKeys.has(idx))) {
          const ratio = clamp((level - 2) / 7, 0, 1);
          // 全图只标实际资源点；普通等级格不画资源缩略图，也不改基础地。
          ctx.globalAlpha = 0.5 + ratio * 0.3;
          ctx.fillStyle = style.c2;
          ctx.beginPath();
          ctx.arc(u, v, 0.9 + ratio * 0.8, 0, Math.PI * 2);
          ctx.fill();
        }
        // 二级是非等级杂色：全图按与近景相同的随机概率稀疏点缀，不读取 level。
        if (state.secondAssets?.length && state.secondDensity > 0) {
          const chance = hash2(x + 91, y - 37, result.seed + state.layerIndex * 19);
          if (chance < state.secondDensity / 100 * 0.32) {
            const assetId = state.secondAssets[Math.floor(hash2(x, y, result.seed + 71) * state.secondAssets.length)];
            const detail = this.assetForId(assetId);
            ctx.globalAlpha = 0.34;
            ctx.fillStyle = assetColor(detail, "#826d49", 0);
            ctx.beginPath();
            ctx.arc(u, v, 0.8 + hash2(x, y, result.seed + 9) * 1.1, 0, Math.PI * 2);
            ctx.fill();
          }
        }
      }
    }
    ctx.globalAlpha = 1;
    return { canvas, minX, minY, maxX: maxX + 1, maxY: maxY + 1 };
  }

  drawStateTextureWash(ctx, states, camera) {
    for (const state of states) {
      if (!state.enabled) continue;
      if (!this.resourceAtlas.has(state.id)) this.resourceAtlas.set(state.id, this.buildStateAtlas(state));
      const atlas = this.resourceAtlas.get(state.id);
      const image = atlas.canvas;
      this.statePath(ctx, state, camera);
      ctx.save();
      ctx.clip();
      ctx.globalAlpha = state.id === this.selectedStateId ? 0.96 : 0.88;
      const p00 = this.project(atlas.minX, atlas.minY, camera);
      const p10 = this.project(atlas.maxX, atlas.minY, camera);
      const p01 = this.project(atlas.minX, atlas.maxY, camera);
      ctx.transform(
        (p10.x - p00.x) / image.width,
        (p10.y - p00.y) / image.width,
        (p01.x - p00.x) / image.height,
        (p01.y - p00.y) / image.height,
        p00.x,
        p00.y,
      );
      ctx.imageSmoothingEnabled = true;
      ctx.drawImage(image, 0, 0);
      ctx.restore();
    }
  }

  drawOrientationOverlays(ctx, camera, exportMode = false, showEditing = true) {
    const operations = this.cellTransforms?.operations || this.result?.project?.cellTransforms?.operations || [];
    if (!operations.length) return;
    const viewW = this.renderWidth || this.width;
    const viewH = this.renderHeight || this.height;
    const bounds = this.visibleCellBounds(camera, viewW, viewH);
    const cells = new Map();
    const largeOps = [];
    const MAX_INTERACTIVE_CELLS = 4096;

    for (const op of operations) {
      const x0 = Math.max(bounds.minX, op.x0);
      const x1 = Math.min(bounds.maxX, op.x1);
      const y0 = Math.max(bounds.minY, op.y0);
      const y1 = Math.min(bounds.maxY, op.y1);
      if (x0 > x1 || y0 > y1) continue;
      const area = (x1 - x0 + 1) * (y1 - y0 + 1);
      if (area > MAX_INTERACTIVE_CELLS && !exportMode && showEditing) {
        largeOps.push({ op, bounds: { x0, y0, x1, y1 } });
        continue;
      }
      for (let y = y0; y <= y1; y++) {
        for (let x = x0; x <= x1; x++) {
          const idx = y * WORLD_SIZE + x;
          const stateIndex = this.result.stateByCell[idx];
          const state = stateIndex >= 0 ? this.result.states[stateIndex] : null;
          if (!state?.enabled) continue;
          if (op.stateIds?.length && !op.stateIds.includes(state.id)) continue;
          if (!cells.has(idx)) cells.set(idx, { x, y, state, typeIndex: this.result.typeByCell[idx], level: this.result.levelByCell[idx] });
        }
      }
    }

    // 同一格只处理一次；各层使用按完整操作序列合成后的矩阵。
    for (const cell of cells.values()) {
      const base = this.transformForCell(cell, "base");
      const detail = this.transformForCell(cell, "detail");
      const resource = this.transformForCell(cell, "resource");
      if ((!base || base.identity) && (!detail || detail.identity) && (!resource || resource.identity)) continue;
      if (base) this.drawBaseGround(ctx, cell, camera);
      if (detail) this.drawSecondDetail(ctx, cell, camera);
      if (resource && camera.zoom > 0.09) this.drawFourthResources(ctx, cell, camera);
      if (!exportMode && showEditing) {
        const p = this.project(cell.x + 0.5, cell.y + 0.5, camera);
        ctx.save();
        ctx.strokeStyle = "rgba(112,241,232,.9)";
        ctx.lineWidth = 1;
        const s = Math.max(2.5, Math.min(7, TILE_W * camera.zoom * 0.55));
        ctx.beginPath();
        ctx.moveTo(p.x - s, p.y);
        ctx.lineTo(p.x, p.y - s * 0.5);
        ctx.lineTo(p.x + s, p.y);
        ctx.lineTo(p.x, p.y + s * 0.5);
        ctx.closePath();
        ctx.stroke();
        ctx.restore();
      }
    }

    // 交互预览中的大范围不逐格重绘；显示青色作用轮廓。导出不走此分支，确保 PNG 实际应用变换。
    for (const { op, bounds: r } of largeOps) {
      ctx.save();
      ctx.strokeStyle = "rgba(112,241,232,.62)";
      ctx.fillStyle = "rgba(74,211,201,.045)";
      ctx.lineWidth = 1;
      ctx.setLineDash([7, 5]);
      if (op.stateIds?.length) {
        for (const state of this.result.states) {
          if (!op.stateIds.includes(state.id) || !state.enabled) continue;
          this.statePath(ctx, state, camera);
          ctx.fill();
          ctx.stroke();
        }
      } else {
        const corners = [[r.x0, r.y0], [r.x1 + 1, r.y0], [r.x1 + 1, r.y1 + 1], [r.x0, r.y1 + 1]];
        ctx.beginPath();
        corners.forEach(([x, y], i) => {
          const p = this.project(x, y, camera);
          if (i === 0) ctx.moveTo(p.x, p.y); else ctx.lineTo(p.x, p.y);
        });
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
      }
      ctx.restore();
    }
  }

  findLevelAsset(state, typeIndex, level) {
    // Lv1 只使用第一层基础地，绝不回退到 2–9 级资源图。
    if (Number(level) === 1) return state?.firstAsset || "builtin:base-ground";
    const type = state.landTypes?.[typeIndex];
    if (!type?.levels?.length) return null;
    return type.levels.find((l) => Number(l.level) === Number(level))?.asset
      || type.levels
        .filter((l) => Number(l.level) >= 2)
        .reduce((best, l) => !best || Math.abs(l.level - level) < Math.abs(best.level - level) ? l : best, null)?.asset
      || null;
  }

  drawBaseGround(ctx, cell, camera) {
    const { x, y, state } = cell;
    const ground = this.assetForId(state.firstAsset)?.colors || ["#b99b63", "#8f7448"];
    const baseColor = ground[1] || "#8f7448";
    // 第一层只由基础地素材决定，不再按资源等级或州 hue 更换地面。
    const base = baseColor;
    ctx.beginPath();
    const box = this.cellPath(ctx, x, y, camera);
    ctx.fillStyle = base;
    ctx.fill();
    ctx.save();
    ctx.clip();
    const asset = this.assetForId(state.firstAsset);
    const image = this.images.get(state.firstAsset);
    const transform = this.transformForCell(cell, "base");
    this.applyCellTransform(ctx, box, transform);
    if (image) {
      ctx.globalAlpha = 0.9;
      ctx.drawImage(image, box.x - 1, box.y - 1, box.w + 2, box.h + 2);
    } else if (asset?.colors) {
      const gradient = ctx.createLinearGradient(box.x, box.y, box.x, box.bottom);
      gradient.addColorStop(0, asset.colors[0]);
      gradient.addColorStop(1, asset.colors[1]);
      ctx.globalAlpha = this.resourceFocus ? 0.5 : 0.62;
      ctx.fillStyle = gradient;
      ctx.fillRect(box.x, box.y, box.w, box.h);
    }
    ctx.restore();
    ctx.globalAlpha = 1;
    ctx.strokeStyle = this.resourceFocus ? "rgba(8,12,10,.34)" : "rgba(30,27,20,.10)";
    ctx.lineWidth = this.resourceFocus ? 0.8 : 0.5;
    ctx.stroke();
    return box;
  }

  drawSecondDetail(ctx, cell, camera) {
    const { x, y, state } = cell;
    if (camera.zoom <= 0.09 || !state.secondAssets?.length) return;
    const seed = this.result.seed;
    const chance = hash2(x + 91, y - 37, seed + state.layerIndex * 19);
    if (chance >= (state.secondDensity || 0) / 100 * 0.32) return;
    const assetId = state.secondAssets[Math.floor(hash2(x, y, seed + 71) * state.secondAssets.length)];
    const image = this.images.get(assetId);
    const asset = this.assetForId(assetId);
    ctx.save();
    ctx.beginPath();
    const box = this.cellPath(ctx, x, y, camera);
    ctx.clip();
    this.applyCellTransform(ctx, box, this.transformForCell(cell, "detail"));
    if (image) {
      const w = box.w * 0.9;
      const h = w * image.height / image.width;
      ctx.globalAlpha = 0.8;
      ctx.drawImage(image, box.x + box.w / 2 - w / 2, box.bottom - h, w, h);
    } else if (box.w > 12 && asset?.colors) {
      // 内置第二层是程序细节，不是资源图，也不参与等级绑定。
      ctx.globalAlpha = 0.34;
      ctx.strokeStyle = asset.colors[0];
      ctx.fillStyle = asset.colors[0];
      ctx.lineWidth = Math.max(0.7, box.w * 0.012);
      const cx = box.x + box.w * (0.35 + hash2(x, y, seed + 9) * 0.3);
      const cy = box.y + box.h * (0.38 + hash2(x, y, seed + 17) * 0.28);
      if (assetId.includes("rock")) {
        ctx.beginPath();
        ctx.moveTo(cx - box.w * 0.12, cy + box.h * 0.08);
        ctx.lineTo(cx - box.w * 0.03, cy - box.h * 0.10);
        ctx.lineTo(cx + box.w * 0.10, cy - box.h * 0.03);
        ctx.lineTo(cx + box.w * 0.14, cy + box.h * 0.09);
        ctx.closePath();
        ctx.fill();
      } else {
        ctx.beginPath();
        ctx.moveTo(cx - box.w * 0.13, cy - box.h * 0.05);
        ctx.lineTo(cx, cy + box.h * 0.03);
        ctx.lineTo(cx + box.w * 0.09, cy - box.h * 0.08);
        ctx.moveTo(cx, cy + box.h * 0.03);
        ctx.lineTo(cx + box.w * 0.02, cy + box.h * 0.13);
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  drawFourthResources(ctx, cell, camera) {
    const { x, y, state, typeIndex, level } = cell;
    if (camera.zoom <= 0.12) return;
    ctx.beginPath();
    const box = this.cellPath(ctx, x, y, camera);
    if (box.w <= 10) return;

    const idx = y * WORLD_SIZE + x;
    const isResourceNode = !this.resourceCellKeys || this.resourceCellKeys.has(idx);
    // 第四层资源只承载 Lv2–9；Lv1 已在一级底图完整绘制，不能借高等级图。
    if (level >= 2 && isResourceNode) {
      const assetId = this.findLevelAsset(state, typeIndex, level);
      const uploaded = assetId ? this.images.get(assetId) : null;
      const type = state.landTypes?.[typeIndex];
      const resource = Number(type?.resource) || 1;
      const image = this.imageFor(assetId, resource, level);
      if (uploaded || this.resourceFocus) {
        if (assetId?.startsWith("v52:")) {
          this.drawWorldResource(ctx, this.assetForId(assetId), image, box, camera, this.resourceFocus ? 1 : 0.9, this.transformForCell(cell, "resource"));
        } else if (uploaded) {
          ctx.save();
          ctx.beginPath();
          this.cellPath(ctx, x, y, camera);
          ctx.clip();
          ctx.globalAlpha = this.resourceFocus ? 1 : 0.94;
          this.applyCellTransform(ctx, box, this.transformForCell(cell, "resource"));
          ctx.drawImage(image, box.x - box.w * 0.06, box.y - box.h * 0.18, box.w * 1.12, box.h * 1.36);
          ctx.restore();
        } else if (box.w > 26) {
          drawResourceIcon(ctx, this.resourceStyle(resource).icon, box.x + box.w / 2, box.y + box.h * 0.46, box.w * 0.28, "rgba(255,248,220,.9)");
        }
      }
    }

    if (level >= 2 && !isResourceNode && box.w > 20) {
      const type = state.landTypes?.[typeIndex];
      const resource = Number(type?.resource) || 1;
      ctx.save();
      ctx.globalAlpha = 0.3;
      ctx.fillStyle = this.resourceStyle(resource).c2;
      ctx.beginPath();
      ctx.arc(box.x + box.w / 2, box.y + box.h / 2, Math.max(1.2, box.w * 0.018), 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }

    if (box.w > 24 && (isResourceNode || camera.zoom >= 0.8)) {
      const label = `L${level}`;
      ctx.font = `700 ${clamp(box.w * 0.15, 8, 13)}px ui-monospace, monospace`;
      const tw = ctx.measureText(label).width + 7;
      const th = clamp(box.w * 0.18, 11, 16);
      const lx = box.x + box.w / 2 - tw / 2;
      const ly = box.bottom - th - 1;
      roundRect(ctx, lx, ly, tw, th, 3);
      ctx.fillStyle = "rgba(12,16,15,.82)";
      ctx.fill();
      ctx.fillStyle = "#ffe0a0";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(label, lx + tw / 2, ly + th / 2 + 0.5);
    }
  }

  drawCells(ctx, camera) {
    const width = this.renderWidth || this.width;
    const height = this.renderHeight || this.height;
    const b = this.visibleCellBounds(camera, width, height);
    const cells = [];
    for (let y = b.minY; y <= b.maxY; y++) {
      for (let x = b.minX; x <= b.maxX; x++) {
        const idx = y * WORLD_SIZE + x;
        const si = this.result.stateByCell[idx];
        if (si < 0) continue;
        const center = this.project(x + 0.5, y + 0.5, camera);
        if (center.x < -180 || center.x > width + 180 || center.y < -220 || center.y > height + 220) continue;
        const state = this.result.states[si];
        cells.push({
          x,
          y,
          state,
          typeIndex: this.result.typeByCell[idx],
          level: this.result.levelByCell[idx],
        });
      }
    }
    // 固定顺序：一级基础地 → 二级杂色 → 三级州界山河 → 四级资源。
    // 同层按 x+y 从远到近绘制，避免大尺寸资源图的遮挡关系颠倒。
    cells.sort((a, b) => (a.x + a.y) - (b.x + b.y) || a.x - b.x);
    for (const cell of cells) this.drawBaseGround(ctx, cell, camera);
    for (const cell of cells) this.drawSecondDetail(ctx, cell, camera);
    this.drawBorderDecor(ctx, camera);
    for (const cell of cells) this.drawFourthResources(ctx, cell, camera);
  }

  borderAssetKind(assetId) {
    const asset = this.assetForId(assetId);
    return asset?.category === "river" || String(assetId).startsWith("builtin:river") || asset?.category === "water"
      ? "river"
      : "mountain";
  }

  borderChainPath(ctx, points, camera, offsetY = 0) {
    ctx.beginPath();
    let started = false;
    for (const point of points || []) {
      if (!point) continue;
      const p = this.project(point.x, point.y, camera);
      if (!started) {
        ctx.moveTo(p.x, p.y + offsetY);
        started = true;
      } else {
        ctx.lineTo(p.x, p.y + offsetY);
      }
    }
    return started;
  }

  drawContinuousMountainRidge(ctx, state, item, camera, assetId) {
    if (!assetId || this.borderAssetKind(assetId) !== "mountain") return;
    const density = clamp(Number(state.borderDensity ?? 38), 0, 100);
    const tiny = TILE_W * camera.zoom < 7;
    const unit = Math.max(0.35, TILE_W * camera.zoom);
    const spacing = tiny ? 3.2 + (1 - density / 100) * 2.8 : Math.max(0.22, 0.52 - density / 100 * 0.26);
    const samples = [];
    let distance = 0;
    let next = 0;
    const points = item.points || [];
    for (let i = 1; i < points.length; i++) {
      const a = points[i - 1];
      const b = points[i];
      const length = Math.hypot(b.x - a.x, b.y - a.y);
      if (!length) continue;
      while (next <= distance + length) {
        const t = (next - distance) / length;
        samples.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, d: next });
        next += spacing;
      }
      distance += length;
    }
    const last = points[points.length - 1];
    if (last && (!samples.length || Math.hypot(samples[samples.length - 1].x - last.x, samples[samples.length - 1].y - last.y) > 0.001)) {
      samples.push({ x: last.x, y: last.y, d: distance });
    }
    if (samples.length < 2) return;
    const screen = samples.map((sample) => ({ ...this.project(sample.x, sample.y, camera), d: sample.d }));
    const upper = [];
    const lower = [];
    const thickness = unit * (tiny ? 0.22 : 0.34);
    for (let i = 0; i < screen.length; i++) {
      const p = screen[i];
      const before = screen[Math.max(0, i - 1)];
      const after = screen[Math.min(screen.length - 1, i + 1)];
      const dx = after.x - before.x;
      const dy = after.y - before.y;
      const len = Math.hypot(dx, dy) || 1;
      const nx = -dy / len;
      const ny = dx / len;
      const peak = 0.76 + 0.24 * Math.sin(p.d * 3.7 + i * 1.83);
      const height = Math.max(tiny ? 1.8 : 6, unit * (tiny ? 0.3 : 0.72) * peak);
      upper.push({ x: p.x + nx * thickness * 0.25, y: p.y + ny * thickness * 0.25 - height });
      lower.push({ x: p.x - nx * thickness * 0.45, y: p.y - ny * thickness * 0.45 + unit * 0.06 });
    }
    ctx.beginPath();
    upper.forEach((p, i) => i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y));
    for (let i = lower.length - 1; i >= 0; i--) ctx.lineTo(lower[i].x, lower[i].y);
    ctx.closePath();
    const asset = this.assetForId(assetId);
    ctx.fillStyle = assetColor(asset, COLORS.mountain, 0);
    ctx.strokeStyle = "rgba(28,26,20,.72)";
    ctx.lineWidth = Math.max(0.7, unit * 0.035);
    ctx.fill();
    ctx.stroke();
    ctx.beginPath();
    upper.forEach((p, i) => i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y));
    ctx.strokeStyle = "rgba(218,211,183,.3)";
    ctx.lineWidth = Math.max(0.55, unit * 0.025);
    ctx.stroke();
  }

  drawBorderDecor(ctx, camera) {
    // 三级州界山河属于地表层；“菱形分界线”和“隔离带”均不控制它。
    if (!this.show.textures) return;
    const viewW = this.renderWidth || this.width;
    const zoom = camera.zoom;
    const tiny = TILE_W * zoom < 7;
    const unit = Math.max(0.35, TILE_W * zoom);
    const visible = [];

    for (const state of this.result.states) {
      if (!state.enabled || state.borderEnabled === false || !state.borderAssets?.length) continue;
      for (const item of state.borderDecor || []) {
        const neighbor = this.result.states.find((s) => s.id === item.neighborStateId);
        const neighborAvailable = !!neighbor?.enabled && neighbor.borderEnabled !== false && !!neighbor.borderAssets?.length;
        if (!shouldDrawStateBorderDecor(state.id, item.neighborStateId, this.selectedStateId, this.selectedStateIds, {
          stateAvailable: true,
          neighborAvailable,
        })) continue;
        if (!item.points?.length) continue;
        visible.push({ state, item });
      }
    }

    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";

    // 第一遍：每条边界都有连续基脊/河床，不依赖随机节点，也不存在孤立山块。
    for (const { state, item } of visible) {
      const kinds = new Set((state.borderAssets || []).map((id) => this.borderAssetKind(id)));
      const hasRiver = kinds.has("river");
      const mountainId = (state.borderAssets || []).find((id) => this.borderAssetKind(id) === "mountain");
      const hasMountain = !!mountainId;
      if (hasMountain) {
        if (this.borderChainPath(ctx, item.points, camera)) {
          ctx.strokeStyle = "rgba(39,37,30,.92)";
          ctx.lineWidth = Math.max(tiny ? 1.1 : 2.2, unit * (tiny ? 0.26 : 0.48));
          ctx.stroke();
          ctx.strokeStyle = "rgba(111,105,87,.88)";
          ctx.lineWidth = Math.max(tiny ? 0.65 : 1.2, unit * (tiny ? 0.13 : 0.22));
          ctx.stroke();
          this.drawContinuousMountainRidge(ctx, state, item, camera, mountainId);
        }
      }
      if (hasRiver) {
        const riverOffset = hasMountain ? Math.max(1.2, unit * 0.16) : 0;
        if (this.borderChainPath(ctx, item.points, camera, riverOffset)) {
          ctx.strokeStyle = "rgba(16,42,51,.96)";
          ctx.lineWidth = Math.max(tiny ? 1.4 : 3, unit * (tiny ? 0.4 : 0.64));
          ctx.stroke();
          ctx.strokeStyle = assetColor(this.assets.get(state.borderAssets.find((id) => this.borderAssetKind(id) === "river")), COLORS.river, 1);
          ctx.lineWidth = Math.max(tiny ? 0.8 : 1.7, unit * (tiny ? 0.22 : 0.34));
          ctx.stroke();
          if (!tiny) {
            ctx.strokeStyle = "rgba(151,218,225,.48)";
            ctx.lineWidth = Math.max(0.6, unit * 0.075);
            ctx.stroke();
          }
        }
      }
    }

    // 第二遍：沿同一折线连续放置重叠峰体/水纹；密度只控制细节间距。
    for (const { state, item } of visible) {
      const density = clamp(Number(state.borderDensity ?? 38), 0, 100);
      for (const assetId of state.borderAssets || []) {
        const kind = this.borderAssetKind(assetId);
        if (kind === "river") continue; // 河流已连续描边，河图仅在近景提供波纹。
        const image = this.images.get(assetId);
        if (!image) continue; // 内置山形由连续山体带绘制，不再放置孤立三角峰。
        // 自定义山图仅作外观；连续基脊已经负责无缝拼接。
        // 近景使用小于峰体宽度的世界坐标间距，让相邻山峰互相重叠。
        const spacing = tiny
          ? 4.5 + (1 - density / 100) * 3.5
          : Math.max(0.22, 0.48 - density / 100 * 0.25);
        let distance = 0;
        let nextPeak = 0;
        for (let i = 1; i < item.points.length; i++) {
          const a = item.points[i - 1];
          const b = item.points[i];
          const edgeLength = Math.hypot(b.x - a.x, b.y - a.y);
          if (!edgeLength) continue;
          while (nextPeak <= distance + edgeLength) {
            const t = (nextPeak - distance) / edgeLength;
            const x = a.x + (b.x - a.x) * t;
            const y = a.y + (b.y - a.y) * t;
            const p = this.project(x, y, camera);
            if (p.x > -160 && p.x < viewW + 160 && p.y > -180 && p.y < (this.renderHeight || this.height) + 180) {
              const w = Math.max(tiny ? 2.2 : 8, unit * (tiny ? 0.55 : 1.18) * (item.scale || 1));
              ctx.save();
              ctx.translate(p.x, p.y + unit * 0.1);
              if (zoom >= 0.09) {
                // 山图保持正向；宽度大于步距，确保相邻峰体相互重叠。
                const drawW = Math.max(w * 1.45, unit * 0.9);
                const drawH = drawW * image.height / image.width;
                ctx.drawImage(image, -drawW / 2, -drawH * 0.82, drawW, drawH);
              }
              ctx.restore();
            }
            nextPeak += spacing;
          }
          distance += edgeLength;
        }
      }

      if (zoom >= 0.09) {
        // 近景水纹沿路径连续分布，但不再用独立河图决定河道是否存在。
        const riverIds = (state.borderAssets || []).filter((id) => this.borderAssetKind(id) === "river");
        if (riverIds.length) {
          const density = clamp(Number(state.borderDensity ?? 38), 0, 100);
          const spacing = Math.max(0.55, 1.5 - density / 100);
          let distance = 0;
          let nextRipple = 0;
          for (let i = 1; i < item.points.length; i++) {
            const a = item.points[i - 1];
            const b = item.points[i];
            const edgeLength = Math.hypot(b.x - a.x, b.y - a.y);
            while (nextRipple <= distance + edgeLength) {
              const t = (nextRipple - distance) / edgeLength;
              const x = a.x + (b.x - a.x) * t;
              const y = a.y + (b.y - a.y) * t;
              const p = this.project(x, y, camera);
              const q = this.project(x + (b.x - a.x) / edgeLength, y + (b.y - a.y) / edgeLength, camera);
              const angle = Math.atan2(q.y - p.y, q.x - p.x);
              const w = Math.max(8, unit * 0.9);
              ctx.save();
              ctx.translate(p.x, p.y);
              ctx.rotate(angle);
              ctx.strokeStyle = "rgba(184,235,238,.55)";
              ctx.lineWidth = Math.max(0.8, unit * 0.055);
              ctx.beginPath();
              ctx.moveTo(-w * 0.4, 0);
              ctx.quadraticCurveTo(0, -w * 0.12, w * 0.4, 0);
              ctx.stroke();
              ctx.restore();
              nextRipple += spacing;
            }
            distance += edgeLength;
          }
        }
      }
    }
    ctx.restore();
  }

  drawRoads(ctx, camera) {
    if (!this.show.roads) return;
    const zoom = camera.zoom;
    for (const road of this.result.roads) {
      if (!road.points?.length) continue;
      ctx.beginPath();
      road.points.forEach((p, i) => {
        const s = this.project(p.x + 0.5, p.y + 0.5, camera);
        if (i === 0) ctx.moveTo(s.x, s.y);
        else ctx.lineTo(s.x, s.y);
      });
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      const widthScale = road.width === 3 ? 1.7 : road.width === 2 ? 1.3 : 1;
      ctx.strokeStyle = "rgba(43,34,22,.82)";
      ctx.lineWidth = clamp(zoom * 13 * widthScale, 1.4, 7 * widthScale);
      ctx.stroke();
      ctx.strokeStyle = assetColor(this.assets.get(road.asset), COLORS.road, 0);
      ctx.lineWidth = clamp(zoom * 6 * widthScale, 0.7, 3.2 * widthScale);
      ctx.stroke();

      const image = this.images.get(road.asset);
      if (image && zoom > 0.15) {
        for (let i = 0; i < road.points.length; i += 3) {
          const p = road.points[i];
          const s = this.project(p.x, p.y, camera);
          const w = clamp(zoom * 180, 12, 50);
          const h = w * image.height / image.width;
          ctx.drawImage(image, s.x - w / 2, s.y + zoom * 80 - h, w, h);
        }
      }
    }
  }

  drawBarriers(ctx, camera) {
    if (!this.show.barriers) return;
    for (const state of this.result.states) {
      if (!state.enabled) continue;
      for (const barrier of state.barrierPaths || []) {
        const points = barrier.points || [];
        if (barrier.kind === "river") {
          ctx.beginPath();
          points.forEach((p, i) => {
            const s = this.project(p.x, p.y, camera);
            if (!i) ctx.moveTo(s.x, s.y);
            else ctx.lineTo(s.x, s.y);
          });
          ctx.strokeStyle = "rgba(13,39,54,.9)";
          ctx.lineWidth = clamp(camera.zoom * 42, 3, 14);
          ctx.lineCap = "round";
          ctx.lineJoin = "round";
          ctx.stroke();
          ctx.strokeStyle = assetColor(this.assets.get(barrier.asset), COLORS.river, 1);
          ctx.lineWidth = clamp(camera.zoom * 27, 1.5, 8);
          ctx.stroke();
        } else {
          const image = this.images.get(barrier.asset);
          for (let i = 0; i < points.length; i += Math.max(2, Math.round(1 / Math.max(camera.zoom, 0.004) / 120))) {
            const p = points[i];
            const s = this.project(p.x, p.y, camera);
            const size = clamp(13 + Math.sqrt(camera.zoom) * 55, 13, 52) * (i % 2 ? 0.82 : 1);
            if (image) {
              const h = size * image.height / image.width;
              ctx.drawImage(image, s.x - size / 2, s.y - h * 0.68, size, h);
            } else {
              ctx.beginPath();
              ctx.moveTo(s.x - size * 0.55, s.y + size * 0.22);
              ctx.lineTo(s.x, s.y - size * 0.55);
              ctx.lineTo(s.x + size * 0.58, s.y + size * 0.22);
              ctx.closePath();
              ctx.fillStyle = assetColor(this.assets.get(barrier.asset), COLORS.mountain, i % 2 ? 0 : 1);
              ctx.fill();
              ctx.strokeStyle = "rgba(20,20,18,.5)";
              ctx.stroke();
            }
          }
        }
      }
    }
  }

  markerSize(camera, city) {
    const cap = city.footprint === 5 ? 76 : 54;
    const base = this.mode === "flat"
      ? 4 + camera.zoom * 48
      : 4 + Math.pow(camera.zoom, 0.8) * 65;
    return clamp(base, 4, cap) * (city.scale || 1);
  }

  drawCities(ctx, camera, exportMode) {
    if (!this.show.cities) return;
    const items = [...this.result.cities, ...this.result.gates].sort((a, b) => a.y - b.y);
    for (const city of items) {
      const p = this.project(city.x, city.y, camera);
      if (!exportMode && (p.x < -100 || p.y < -100 || p.x > this.width + 100 || p.y > this.height + 100)) continue;
      const size = this.markerSize(camera, city);
      const image = this.images.get(city.asset);
      const isGate = city.kind === "gate";
      ctx.save();
      ctx.translate(p.x, p.y);
      if (image) {
        const h = size * image.height / image.width;
        ctx.drawImage(image, -size / 2, -h + size * 0.32, size, h);
      } else {
        ctx.beginPath();
        if (isGate) {
          ctx.moveTo(-size * 0.38, size * 0.20);
          ctx.lineTo(-size * 0.38, -size * 0.20);
          ctx.lineTo(0, -size * 0.43);
          ctx.lineTo(size * 0.38, -size * 0.20);
          ctx.lineTo(size * 0.38, size * 0.20);
          ctx.closePath();
        } else {
          ctx.rect(-size * 0.34, -size * 0.30, size * 0.68, size * 0.50);
          ctx.rect(-size * 0.46, size * 0.08, size * 0.92, size * 0.16);
          for (const side of [-1, 1]) {
            ctx.rect(side * size * 0.38 - size * 0.08, -size * 0.18, size * 0.16, size * 0.42);
          }
        }
        const asset = this.assets.get(city.asset);
        ctx.fillStyle = assetColor(asset, isGate ? "#8b7654" : "#b7a178", 0);
        ctx.fill();
        ctx.strokeStyle = city.isCapital ? "#f4d276" : "rgba(24,20,15,.85)";
        ctx.lineWidth = city.isCapital ? 2 : 1.2;
        ctx.stroke();
        ctx.fillStyle = "rgba(31,27,21,.8)";
        ctx.fillRect(-size * 0.10, -size * 0.04, size * 0.20, size * 0.24);
      }
      if (size >= 22) {
        const badgeW = city.level >= 10 ? 27 : 21;
        const badgeH = clamp(9 + size * 0.16, 11, 15);
        const badgeY = size * 0.24;
        roundRect(ctx, -badgeW / 2, badgeY, badgeW, badgeH, badgeH / 2);
        ctx.fillStyle = city.isCapital ? "rgba(112,79,25,.94)" : "rgba(17,20,22,.86)";
        ctx.fill();
        ctx.fillStyle = city.isCapital ? "#ffe6a1" : "#e9e3d5";
        ctx.font = `${clamp(size * 0.19, 8, 10)}px ui-monospace, monospace`;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        const gatePrefix = city.passageKind === "mountainPass" ? "山 " : city.passageKind === "riverCrossing" ? "渡 " : "关 ";
        ctx.fillText(`${isGate ? gatePrefix : ""}${city.level}`, 0, badgeY + badgeH / 2 + 0.5);
      }
      ctx.restore();
    }
  }

  drawLabels(ctx, camera, exportMode) {
    if (!this.show.labels) return;
    const labels = this.result.states.filter((s) => s.enabled).sort((a, b) => {
      return Number(b.id === this.selectedStateId) - Number(a.id === this.selectedStateId) || b.layerIndex - a.layerIndex;
    });
    const occupied = [];
    for (const state of labels) {
      const p = this.project(state.anchor.x, state.anchor.y, camera);
      const selected = state.id === this.selectedStateId;
      // 全图也尝试显示州名；下方的标签碰撞检测会自动省略重叠项。
      if (!exportMode && (p.x < 0 || p.y < 0 || p.x > this.width || p.y > this.height)) continue;
      ctx.font = `${selected ? 600 : 500} 11px "Noto Sans SC", "Microsoft YaHei", sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      const text = state.name;
      const w = ctx.measureText(text).width + 14;
      const y = p.y - (selected ? 18 : 8);
      const box = { x: p.x - w / 2 - 3, y: y - 11, w: w + 6, h: 22 };
      if (!selected && occupied.some((o) => box.x < o.x + o.w && box.x + box.w > o.x && box.y < o.y + o.h && box.y + box.h > o.y)) continue;
      occupied.push(box);
      roundRect(ctx, p.x - w / 2, y - 9, w, 18, 9);
      ctx.fillStyle = selected ? "rgba(74,55,25,.90)" : "rgba(10,15,18,.68)";
      ctx.fill();
      ctx.strokeStyle = selected ? "rgba(242,210,139,.8)" : "rgba(235,225,198,.16)";
      ctx.lineWidth = 1;
      ctx.stroke();
      ctx.fillStyle = selected ? "#ffe4a3" : "rgba(244,239,227,.86)";
      ctx.fillText(text, p.x, y + 0.5);
    }
  }

  drawHover(ctx) {
    if (this.selectionRect) {
      const r = this.selectionRect;
      const corners = [[r.x0, r.y0], [r.x1 + 1, r.y0], [r.x1 + 1, r.y1 + 1], [r.x0, r.y1 + 1]];
      ctx.beginPath();
      corners.forEach(([x, y], i) => {
        const p = this.project(x, y, this.camera);
        if (i === 0) ctx.moveTo(p.x, p.y); else ctx.lineTo(p.x, p.y);
      });
      ctx.closePath();
      ctx.fillStyle = "rgba(83,208,220,.08)";
      ctx.fill();
      ctx.strokeStyle = "#75e2e7";
      ctx.lineWidth = 1.4;
      ctx.setLineDash([7, 4]);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    const cell = this.selectedCell || (this.hover?.kind === "cell" && this.hover.state ? this.hover : null);
    if (!cell || cell.x == null) return;
    ctx.beginPath();
    this.cellPath(ctx, cell.x, cell.y, this.camera);
    ctx.strokeStyle = this.selectedCell ? "#7df5ef" : "#fff0b8";
    ctx.lineWidth = this.selectedCell ? 2.2 : 1.6;
    ctx.stroke();
  }

  renderScene(ctx, width, height, camera, options = {}) {
    this.renderWidth = width;
    this.renderHeight = height;
    ctx.save();
    ctx.setTransform(options.pixelRatio || 1, 0, 0, options.pixelRatio || 1, 0, 0);
    this.drawSeaAndWorld(ctx, width, height, camera);
    if (!this.result) {
      ctx.fillStyle = "#a8adac";
      ctx.font = "14px sans-serif";
      ctx.textAlign = "center";
      ctx.fillText("完成左侧配置后，点击「生成地图」", width / 2, height / 2);
      ctx.restore();
      return;
    }
    this.drawStates(ctx, camera, !!options.exportMode, options.showEditing !== false);
    this.drawBarriers(ctx, camera);
    this.drawRoads(ctx, camera);
    this.drawCities(ctx, camera, !!options.exportMode);
    this.drawLabels(ctx, camera, !!options.exportMode);
    if (!options.exportMode && options.showEditing !== false) this.drawHover(ctx);
    if (options.exportMode) this.drawExportDecorations(ctx, width, height);
    ctx.restore();
  }

  drawExportDecorations(ctx, width, height) {
    ctx.fillStyle = "rgba(8,12,15,.78)";
    ctx.fillRect(0, 0, width, 58);
    ctx.fillStyle = "#f0dfb3";
    ctx.font = "600 23px 'Noto Serif SC', 'Microsoft YaHei', serif";
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(this.result.project.name || "星尘世界地图", 30, 29);
    const s = this.result.stats;
    ctx.fillStyle = "rgba(235,232,220,.65)";
    ctx.font = "12px ui-sans-serif, sans-serif";
    ctx.textAlign = "right";
    ctx.fillText(`${s.states} 州 · ${s.cities} 城 · ${s.gates} 关 · ${s.resourceNodes} 资源点 · ${s.roads} 道路 · seed ${this.result.seed}`, width - 30, 30);
  }

  async exportPng() {
    await this.waitForImages();
    this.resourceAtlas.clear();
    const width = 2400;
    const height = 1600;
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    const savedMode = this.mode;
    // 导出使用与屏幕相同的投影，独立计算相机，不改变用户当前视图。
    const b = this.mapBounds();
    const bw = Math.max(1, b.maxX - b.minX);
    const bh = Math.max(1, b.maxY - b.minY);
    const zoom = Math.min((width - 180) / bw, (height - 170) / bh);
    const camera = {
      zoom,
      x: width / 2 - ((b.minX + b.maxX) / 2) * zoom,
      y: height / 2 + 34 - ((b.minY + b.maxY) / 2) * zoom,
    };
    this.renderScene(ctx, width, height, camera, { exportMode: true });
    return new Promise((resolve, reject) => canvas.toBlob((blob) => {
      if (blob) resolve(blob);
      else reject(new Error("PNG 编码失败"));
    }, "image/png"));
  }

  async exportCurrentPng() {
    await this.waitForImages();
    const width = this.width;
    const height = this.height;
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(width * this.dpr);
    canvas.height = Math.round(height * this.dpr);
    const ctx = canvas.getContext("2d");
    // 保留当前相机、尺寸和显示开关，但不把当前格/框选/方向标记写入图片。
    this.renderScene(ctx, width, height, this.camera, {
      exportMode: false,
      showEditing: false,
      pixelRatio: this.dpr,
    });
    return new Promise((resolve, reject) => canvas.toBlob((blob) => {
      if (blob) resolve(blob);
      else reject(new Error("PNG 编码失败"));
    }, "image/png"));
  }
}
