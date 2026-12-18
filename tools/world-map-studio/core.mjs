/**
 * 星尘世界地图生成器 - 纯数据与生成算法。
 * 不依赖 DOM，便于 Node 测试；坐标与服务端地形串口径见 README。
 */

export const WORLD_SIZE = 1250;
export const TERRAIN_STRIDE = 1251;
export const TERRAIN_LENGTH = TERRAIN_STRIDE * TERRAIN_STRIDE;
export const MAP_SCHEMA = "stardust.world-map/v1";
export const TAU = Math.PI * 2;

export const RESOURCE_TYPES = {
  1: "木材",
  2: "石料",
  3: "铁矿",
  4: "粮食",
};

const LEVEL_CODES = [
  91, 92, 93, 94, 81, 82, 83, 84, 71, 72, 73, 74, 61, 62, 63, 64,
  51, 52, 53, 54, 41, 42, 43, 44, 31, 32, 33, 34, 22, 23, 24, 25, 11, 12,
];
const CODE_CHARS = "abcdefghijklmnopqrstuvwxyzABCDEFGH";
const CODE_TO_CHAR = new Map(LEVEL_CODES.map((code, i) => [code, CODE_CHARS[i]]));

export const BUILTIN_ASSETS = [
  { id: "builtin:sand", category: "layer1", name: "星尘沙原", colors: ["#b99b63", "#8f7448"] },
  { id: "builtin:grass", category: "layer1", name: "青绿旷野", colors: ["#708354", "#4d603d"] },
  { id: "builtin:stone", category: "layer1", name: "灰岩荒地", colors: ["#858071", "#5e5b51"] },
  { id: "builtin:ember", category: "layer1", name: "赤焦土", colors: ["#9a6750", "#68483d"] },

  { id: "builtin:detail-crack", category: "layer2", name: "干裂与碎石", colors: ["#725d3f", "#92794f"] },
  { id: "builtin:detail-grass", category: "layer2", name: "草丛斑块", colors: ["#425b35", "#78905b"] },
  { id: "builtin:detail-rock", category: "layer2", name: "裸露岩层", colors: ["#56534b", "#898477"] },
  { id: "builtin:detail-flowers", category: "layer2", name: "浅色野花", colors: ["#b6a779", "#e0d3a2"] },

  { id: "builtin:land-wood", category: "land", name: "林地资源", resource: 1, colors: ["#476b3d", "#7d9a55"] },
  { id: "builtin:land-stone", category: "land", name: "石矿资源", resource: 2, colors: ["#6e6b62", "#a39b86"] },
  { id: "builtin:land-iron", category: "land", name: "铁矿资源", resource: 3, colors: ["#735d55", "#a78370"] },
  { id: "builtin:land-food", category: "land", name: "粮田资源", resource: 4, colors: ["#9a843d", "#d0b95e"] },

  { id: "builtin:city-palisade", category: "city", name: "木寨 / 1–3 级", colors: ["#76543a", "#c09a62"] },
  { id: "builtin:city-stone", category: "city", name: "石城 / 4–7 级", colors: ["#656763", "#b9b4a2"] },
  { id: "builtin:city-royal", category: "city", name: "王城 / 8–10 级", colors: ["#765736", "#e0c078"] },

  { id: "builtin:river-blue", category: "river", name: "蓝水河段", colors: ["#2f6f86", "#79b7c4"] },
  { id: "builtin:river-jade", category: "river", name: "碧玉水河段", colors: ["#34766b", "#83bda7"] },
  { id: "builtin:mountain-gray", category: "mountain", name: "灰色山岭", colors: ["#55564f", "#929084"] },
  { id: "builtin:mountain-brown", category: "mountain", name: "褐色荒山", colors: ["#654d3d", "#9d8060"] },

  { id: "builtin:road-dirt", category: "road", name: "土路", colors: ["#80633f", "#c3a16a"] },
  { id: "builtin:road-stone", category: "road", name: "石道", colors: ["#68645a", "#a9a08c"] },
];

export const ASSET_CATEGORIES = [
  { id: "layer1", name: "第一层 · 单张地皮", multiple: false },
  { id: "layer2", name: "第二层 · 多图混合", multiple: true },
  { id: "land", name: "第三层 · 土地等级", multiple: true },
  { id: "city", name: "城池", multiple: true },
  { id: "river", name: "河流", multiple: true },
  { id: "road", name: "道路", multiple: true },
  { id: "mountain", name: "山体", multiple: true },
];

const LAYER_BASE = [
  { id: "L1", name: "外围出生州", kind: "spawn", count: 8, size: 140, passCount: 2, cityCount: 3, levelMin: 1, levelMax: 4 },
  { id: "L2", name: "中间资源州", kind: "resource", count: 4, size: 110, passCount: 2, cityCount: 4, levelMin: 4, levelMax: 7 },
  { id: "L3", name: "内层资源州", kind: "resource", count: 3, size: 85, passCount: 2, cityCount: 4, levelMin: 5, levelMax: 8 },
  { id: "L4", name: "中央核心州", kind: "core", count: 1, size: 50, passCount: 0, cityCount: 1, levelMin: 8, levelMax: 10 },
];
export const SIZE_LAYOUT_VERSION = 2;

function recommendedLayerSize(layer, layerIndex, layerCount) {
  if (layer?.kind === "core") return 50;
  return [140, 110, 85][layerIndex] ?? 85;
}

const LAYER_HUES = [32, 82, 154, 268];

function clamp(value, min, max) {
  return Math.max(min, Math.min(max, value));
}

function int(value, fallback, min, max) {
  const n = Number.parseInt(value, 10);
  if (!Number.isFinite(n)) return fallback;
  return clamp(n, min, max);
}

export function widOf(x, y) {
  return x * 10000 + y;
}

export function cellOfWid(wid) {
  return { x: Math.floor(wid / 10000), y: wid % 10000 };
}

export function normalizeSeed(seed) {
  const n = Number(seed);
  return Number.isFinite(n) ? Math.floor(n) : hashString(String(seed ?? "stardust"));
}

export function hashString(text) {
  let h = 2166136261 >>> 0;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

function mulberry32(seed) {
  let a = seed >>> 0;
  return function random() {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function hash2(x, y, seed) {
  let h = Math.imul(x | 0, 374761393) + Math.imul(y | 0, 668265263) + Math.imul(seed | 0, 1442695041);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

function smooth(t) {
  return t * t * (3 - 2 * t);
}

function valueNoise(x, y, seed) {
  const x0 = Math.floor(x);
  const y0 = Math.floor(y);
  const tx = smooth(x - x0);
  const ty = smooth(y - y0);
  const a = hash2(x0, y0, seed);
  const b = hash2(x0 + 1, y0, seed);
  const c = hash2(x0, y0 + 1, seed);
  const d = hash2(x0 + 1, y0 + 1, seed);
  const ab = a + (b - a) * tx;
  const cd = c + (d - c) * tx;
  return ab + (cd - ab) * ty;
}

function stateName(layer, index) {
  if (layer.kind === "core") return layer.count > 1 ? `核心州 ${String(index + 1).padStart(2, "0")}` : "中央核心州";
  return `${layer.name.replace(/州$/, "")} ${String(index + 1).padStart(2, "0")}`;
}

export function createLandTypes(layer, layerIndex, stateIndex = 0) {
  const base = layer.kind === "core" ? 7 : Math.min(7, 1 + layerIndex * 2);
  const defs = [
    ["wood", "木材地", 1, "builtin:land-wood"],
    ["stone", "石料地", 2, "builtin:land-stone"],
    ["iron", "铁矿地", 3, "builtin:land-iron"],
    ["food", "粮田", 4, "builtin:land-food"],
  ];
  return defs.map(([id, name, resource, asset]) => ({
    id: `${layer.id}-S${String(stateIndex + 1).padStart(2, "0")}-${id}`,
    key: id,
    name,
    resource,
    levels: [0, 1, 2].map((offset) => ({
      level: Math.min(9, base + offset),
      asset,
    })),
  }));
}

export function createStateConfig(layer, layerIndex, index) {
  const id = `${layer.id}-S${String(index + 1).padStart(2, "0")}`;
  return {
    id,
    layerId: layer.id,
    kind: layer.kind,
    name: stateName(layer, index),
    enabled: true,
    size: layer.size,
    sizeOverride: false,
    passCount: layer.passCount,
    cityCount: layer.cityCount,
    levelMin: layer.levelMin,
    levelMax: layer.levelMax,
    firstAsset: "builtin:sand",
    secondAssets: ["builtin:detail-crack", "builtin:detail-rock"],
    secondDensity: 35,
    landTypes: createLandTypes(layer, layerIndex, index),
    barrier: layer.kind === "core" ? "none" : "river",
    barrierDensity: 65,
    riverAsset: "builtin:river-blue",
    mountainAsset: "builtin:mountain-gray",
  };
}

export function createDefaultProject() {
  const layers = [LAYER_BASE[0], LAYER_BASE[1], { ...LAYER_BASE[3], id: "L3" }];
  const project = {
    schema: MAP_SCHEMA,
    name: "星尘 · 三层州新世界",
    seed: 20261217,
    worldSize: WORLD_SIZE,
    layerCount: 3,
    autoRoads: true,
    boundaryStyle: "natural",
    boundaryRoughness: 65,
    boundaryAffinity: 70,
    sizeLayoutVersion: SIZE_LAYOUT_VERSION,
    layers,
    states: [],
    cityLevels: Array.from({ length: 10 }, (_, i) => ({
      level: i + 1,
      scale: 1,
      asset: i < 3 ? "builtin:city-palisade" : i < 8 ? "builtin:city-stone" : "builtin:city-royal",
    })),
    roadAsset: "builtin:road-dirt",
    roadWidth: 1,
    resourceNodeDensity: 0.5,
    exportTerrainStrings: true,
  };
  syncStates(project);
  return project;
}

/** 调整 3/4 层；保留相同 layerId 下已有州的独立配置。 */
export function setLayerCount(project, count) {
  const nextCount = int(count, 3, 3, 4);
  if (nextCount === project.layerCount) return project;
  const oldStates = structuredClone(project.states || []);
  const bases = nextCount === 3
    ? [LAYER_BASE[0], LAYER_BASE[1], { ...LAYER_BASE[3], id: "L3" }]
    : LAYER_BASE;
  const oldCore = project.layers?.find((l) => l.kind === "core");
  if (oldCore) {
    const targetId = nextCount === 3 ? "L3" : "L4";
    for (const state of oldStates.filter((s) => s.layerId === oldCore.id || s.kind === "core")) {
      const suffix = state.id.split("-S")[1] || "01";
      state.id = `${targetId}-S${suffix}`;
      state.layerId = targetId;
      state.kind = "core";
    }
  }
  project.layerCount = nextCount;
  project.layers = bases.map((v) => ({ ...v }));
  project.sizeLayoutVersion = SIZE_LAYOUT_VERSION;
  project.states = oldStates;
  for (const state of project.states) {
    const layer = project.layers.find((l) => l.id === state.layerId);
    if (layer && state.sizeOverride !== true) state.size = layer.size;
  }
  syncStates(project);
  return project;
}

export function syncStates(project) {
  // 早期三层示例误用了 L4 作为核心层 ID；读取旧工程时统一迁移到 L3。
  if (Number(project.layerCount) === 3 && project.layers?.length === 3) {
    const coreLayer = project.layers.find((l) => l.kind === "core");
    if (coreLayer && coreLayer.id !== "L3") {
      const oldId = coreLayer.id;
      coreLayer.id = "L3";
      for (const state of project.states || []) {
        if (state.layerId === oldId) {
          state.id = state.id.replace(oldId, "L3");
          state.layerId = "L3";
        }
      }
    }
  }
  const old = new Map((project.states || []).map((s) => [s.id, s]));
  const next = [];
  project.layers.forEach((layer, layerIndex) => {
    if (project.sizeLayoutVersion !== SIZE_LAYOUT_VERSION && Number(layer.size) === 100) {
      layer.size = recommendedLayerSize(layer, layerIndex, project.layerCount);
    }
    layer.size = int(layer.size, recommendedLayerSize(layer, layerIndex, project.layerCount), 20, 220);
    layer.passCount = int(layer.passCount, 2, 0, 8);
    layer.cityCount = int(layer.cityCount, 3, 1, 12);
    layer.levelMin = int(layer.levelMin, 1, 1, 10);
    layer.levelMax = int(layer.levelMax, 10, 1, 10);
    if (layer.levelMin > layer.levelMax) layer.levelMin = layer.levelMax;
    for (let i = 0; i < layer.count; i++) {
      const id = `${layer.id}-S${String(i + 1).padStart(2, "0")}`;
      const previous = old.get(id);
      const fresh = createStateConfig(layer, layerIndex, i);
      if (previous) {
        next.push({
          ...fresh,
          ...previous,
          id,
          layerId: layer.id,
          kind: layer.kind,
          name: previous.name || stateName(layer, i),
          sizeOverride: previous.sizeOverride === true || (previous.size !== undefined && Number(previous.size) !== 100 && previous.sizeOverride !== false),
          size: previous.sizeOverride === true || (previous.size !== undefined && Number(previous.size) !== 100 && previous.sizeOverride !== false)
            ? previous.size
            : layer.size,
        });
      } else {
        next.push(fresh);
      }
    }
  });
  project.states = next;
  project.sizeLayoutVersion = SIZE_LAYOUT_VERSION;
  return project;
}

export function updateLayer(project, layerId, patch) {
  const layer = project.layers.find((l) => l.id === layerId);
  if (!layer) return;
  Object.assign(layer, patch);
  if (patch.count !== undefined) layer.count = int(layer.count, 1, 1, 24);
  if (patch.size !== undefined) {
    const layerIndex = project.layers.findIndex((l) => l.id === layerId);
    layer.size = int(layer.size, recommendedLayerSize(layer, layerIndex, project.layerCount), 20, 220);
  }
  if (patch.passCount !== undefined) layer.passCount = int(layer.passCount, 0, 0, 8);
  if (patch.cityCount !== undefined) layer.cityCount = int(layer.cityCount, 1, 1, 12);
  if (patch.levelMin !== undefined) layer.levelMin = int(layer.levelMin, 1, 1, 10);
  if (patch.levelMax !== undefined) layer.levelMax = int(layer.levelMax, 10, 1, 10);
  if (layer.levelMin > layer.levelMax) layer.levelMin = layer.levelMax;
  for (const state of project.states.filter((s) => s.layerId === layerId)) {
    if (patch.size !== undefined && state.sizeOverride !== true) state.size = layer.size;
    if (patch.passCount !== undefined) state.passCount = layer.passCount;
    if (patch.cityCount !== undefined) state.cityCount = layer.cityCount;
    if (patch.levelMin !== undefined) state.levelMin = layer.levelMin;
    if (patch.levelMax !== undefined) state.levelMax = layer.levelMax;
  }
  syncStates(project);
}

export function resetStateSizeToLayer(project, stateId) {
  const state = project.states.find((s) => s.id === stateId);
  const layer = project.layers.find((l) => l.id === state?.layerId);
  if (!state || !layer) return;
  state.sizeOverride = false;
  state.size = layer.size;
}

export function duplicateStateTerrain(project, sourceId, targetLayerId = null) {
  const source = project.states.find((s) => s.id === sourceId);
  if (!source) return;
  for (const target of project.states) {
    if (target.id === source.id) continue;
    if (targetLayerId && target.layerId !== targetLayerId) continue;
    target.firstAsset = source.firstAsset;
    target.secondAssets = [...source.secondAssets];
    target.secondDensity = source.secondDensity;
    target.landTypes = structuredClone(source.landTypes);
    target.barrier = source.barrier;
    target.barrierDensity = source.barrierDensity;
    target.riverAsset = source.riverAsset;
    target.mountainAsset = source.mountainAsset;
  }
}

export function resourceCode(level, resource) {
  const lv = clamp(int(level, 1, 1, 9), 1, 9);
  const res = int(resource, 1, 1, 4);
  if (lv === 1) return res === 4 ? 12 : 11;
  if (lv === 2) return { 1: 22, 2: 23, 3: 24, 4: 25 }[res];
  return lv * 10 + res;
}

function codeToChar(code) {
  return CODE_TO_CHAR.get(code) || "G";
}

function hslToRgb(h, s, l) {
  h = ((h % 360) + 360) % 360;
  s /= 100;
  l /= 100;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  let r = 0, g = 0, b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  return [Math.round((r + m) * 255), Math.round((g + m) * 255), Math.round((b + m) * 255)];
}

function stateSizeWeight(state) {
  return clamp(int(state?.size, 100, 20, 220) / 100, 0.2, 2.2);
}

/**
 * 同心方形环：inner/outer 是中心到方形四边的半边长（Godot 单位），
 * 不是外接圆半径。方形环面积为 4*(outer²-inner²)，因此直接按
 * Σ 州大小权重分配面积；相邻层共用边界，最内层闭合到世界中心。
 */
export function computeRadialBands(project, worldHalf = WORLD_SIZE / 2) {
  const layers = project.layers || [];
  const weights = layers.map((layer) => {
    const states = (project.states || []).filter((s) => s.layerId === layer.id);
    return states.reduce((sum, s) => sum + stateSizeWeight(s), Number(layer.count) || 1);
  });
  const total = weights.reduce((a, b) => a + b, 0) || 1;
  let remaining = total;
  let outer = worldHalf;
  return layers.map((layer, i) => {
    remaining = Math.max(0, remaining - weights[i]);
    const inner = i === layers.length - 1 ? 0 : worldHalf * Math.sqrt(remaining / total);
    const band = {
      layerId: layer.id,
      inner,
      outer,
      innerT: inner / worldHalf,
      outerT: outer / worldHalf,
      shape: "square",
    };
    outer = inner;
    return band;
  });
}

/** 方形边界上的归一化周长位置（0..1，从上边中点顺时针）转为展开角。 */
function squarePerimeterAngle(fraction) {
  const position = clamp(fraction, 0, 1) * 8;
  const segment = Math.min(7, Math.floor(position));
  const t = position - segment;
  let x = 0, y = -1;
  switch (segment) {
    case 0: x = t; y = -1; break;            // 上边中点 -> 右上角
    case 1: x = 1; y = -1 + t; break;        // 右上角 -> 右边中点
    case 2: x = 1; y = t; break;             // 右边中点 -> 右下角
    case 3: x = 1 - t; y = 1; break;         // 右下角 -> 下边中点
    case 4: x = -t; y = 1; break;             // 下边中点 -> 左下角
    case 5: x = -1; y = 1 - t; break;        // 左下角 -> 左边中点
    case 6: x = -1; y = -t; break;           // 左边中点 -> 左上角
    default: x = -1 + t; y = -1; break;      // 左上角 -> 上边中点
  }
  let angle = Math.atan2(y, x);
  while (angle < -Math.PI / 2 - 1e-10) angle += TAU;
  return angle;
}

const SQUARE_CORNER_ANGLES = [-Math.PI / 4, Math.PI / 4, Math.PI * 0.75, Math.PI * 1.25];

/** 射线与同心方形的交点；half 是中心到四边的距离。 */
function squarePointAtAngle(cx, cy, half, angle) {
  let dx = Math.cos(angle);
  let dy = Math.sin(angle);
  if (Math.abs(dx) < 1e-12) dx = 0;
  if (Math.abs(dy) < 1e-12) dy = 0;
  const scale = Math.max(Math.abs(dx), Math.abs(dy)) || 1;
  return { x: cx + (dx / scale) * half, y: cy + (dy / scale) * half };
}

function anglesWithSquareCorners(start, end, steps) {
  const angles = Array.from({ length: steps + 1 }, (_, i) => start + ((end - start) * i) / steps);
  for (const corner of SQUARE_CORNER_ANGLES) {
    let a = corner;
    while (a < start - 1e-10) a += TAU;
    while (a > start + TAU) a -= TAU;
    if (a > start + 1e-8 && a < end - 1e-8) angles.push(a);
  }
  angles.sort((a, b) => a - b);
  return angles.filter((a, i) => i === 0 || Math.abs(a - angles[i - 1]) > 1e-7);
}

function computeLayerAngles(configs) {
  const weights = configs.map(stateSizeWeight);
  const total = weights.reduce((a, b) => a + b, 0) || 1;
  let cursor = 0;
  const angles = [squarePerimeterAngle(0)];
  for (const weight of weights) {
    cursor += weight / total;
    angles.push(squarePerimeterAngle(cursor));
  }
  angles[angles.length - 1] = Math.PI * 1.5;
  return angles;
}

function normAngle(a) {
  a %= TAU;
  return a < 0 ? a + TAU : a;
}

function pointInPolygon(x, y, polygon) {
  if (!polygon?.length) return false;
  let inside = false;
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const a = polygon[i];
    const b = polygon[j];
    const crosses = (a.y > y) !== (b.y > y);
    if (crosses && x < ((b.x - a.x) * (y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}

function buildScanlines(polygon, bbox) {
  const rows = new Map();
  for (let y = bbox.minY; y <= bbox.maxY; y++) {
    const scanY = y + 0.5;
    const intersections = [];
    for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
      const a = polygon[i];
      const b = polygon[j];
      if ((a.y > scanY) === (b.y > scanY)) continue;
      intersections.push(a.x + ((b.x - a.x) * (scanY - a.y)) / (b.y - a.y));
    }
    intersections.sort((a, b) => a - b);
    if (intersections.length) rows.set(y, intersections);
  }
  return rows;
}

function insideScanlines(state, x, y) {
  const intersections = state.scanlines?.get(Math.floor(y));
  if (!intersections?.length) return false;
  let inside = false;
  for (let i = 0; i + 1 < intersections.length; i += 2) {
    if (x >= intersections[i] && x <= intersections[i + 1]) return true;
  }
  return inside;
}

function pathPointAt(path, t) {
  if (!path?.length) return null;
  const value = clamp(t, 0, 1) * (path.length - 1);
  const i = Math.min(path.length - 2, Math.floor(value));
  const f = value - i;
  return {
    x: path[i].x + (path[i + 1].x - path[i].x) * f,
    y: path[i].y + (path[i + 1].y - path[i].y) * f,
  };
}

function pathPointAtAngle(path, angles, theta) {
  if (!path?.length) return null;
  if (theta <= angles[0]) return { ...path[0] };
  if (theta >= angles[angles.length - 1]) return { ...path[path.length - 1] };
  let low = 0;
  let high = angles.length - 1;
  while (high - low > 1) {
    const mid = (low + high) >> 1;
    if (angles[mid] <= theta) low = mid;
    else high = mid;
  }
  const span = angles[low + 1] - angles[low];
  const f = span > 1e-9 ? (theta - angles[low]) / span : 0;
  return {
    x: path[low].x + (path[low + 1].x - path[low].x) * f,
    y: path[low].y + (path[low + 1].y - path[low].y) * f,
  };
}

function sharedOuterPathForSector(sharedOuter, startAngle, endAngle) {
  if (!sharedOuter?.innerSectors?.length) return null;
  const points = [];
  const angles = [];
  const add = (angle, p) => {
    if (!p) return;
    const last = points[points.length - 1];
    if (last && Math.abs(last.x - p.x) < 1e-7 && Math.abs(last.y - p.y) < 1e-7) return;
    points.push({ ...p });
    angles.push(angle);
  };
  for (const sector of sharedOuter.innerSectors) {
    if (sector.endAngle <= startAngle + 1e-9 || sector.startAngle >= endAngle - 1e-9) continue;
    const from = Math.max(startAngle, sector.startAngle);
    const to = Math.min(endAngle, sector.endAngle);
    add(from, pathPointAtAngle(sector.points, sector.angles, from));
    for (let i = 0; i < sector.angles.length; i++) {
      const a = sector.angles[i];
      if (a > from + 1e-8 && a < to - 1e-8) add(a, sector.points[i]);
    }
    add(to, pathPointAtAngle(sector.points, sector.angles, to));
  }
  return points.length >= 2 ? { points, angles } : null;
}

function appendPath(target, path, skipFirst = false) {
  for (let i = skipFirst ? 1 : 0; i < path.length; i++) target.push(path[i]);
}

function circularNoise(theta, seed, frequency = 2.2, octaves = 3) {
  let sum = 0;
  let weight = 0;
  let amplitude = 0.58;
  for (let octave = 0; octave < octaves; octave++) {
    const f = frequency * 2.05 ** octave;
    sum += valueNoise(
      Math.cos(theta) * f + 17.31 + octave * 5.7,
      Math.sin(theta) * f - 9.17 - octave * 3.9,
      seed + octave * 1013,
    ) * amplitude;
    weight += amplitude;
    amplitude *= 0.46;
  }
  return sum / weight;
}

function buildNaturalLayout(project, layer, layerIndex, cx, cy, worldHalf, seed, band, sharedOuter = null) {
  const innerBase = band.inner;
  const outerBase = band.outer;
  const outerFixed = band.outerT >= 0.999999;
  const configs = project.states
    .filter((s) => s.layerId === layer.id)
    .sort((a, b) => Number(a.id.split("-S")[1]) - Number(b.id.split("-S")[1]));
  const angles = computeLayerAngles(configs);
  const count = configs.length;
  const pitch = TAU / Math.max(1, count);
  const roughness = clamp(Number(project.boundaryRoughness ?? 65), 0, 100) / 100;
  const warpAmount = 24 * roughness * (layer.kind === "core" ? 0.7 : 1);
  const sideSteps = 20;
  const innerSectors = [];

  function baseRadius(which) {
    return which === "inner" ? innerBase : outerBase;
  }

  function ringRadius(which, theta) {
    const base = baseRadius(which);
    if (base < 1) return 0;
    if (which === "outer" && outerFixed) return base;
    const broad = circularNoise(theta + (which === "inner" ? 0.17 : -0.11), seed + (which === "inner" ? 317 : 619) + layerIndex * 97, 2.0, 3);
    const fine = circularNoise(theta + 0.41, seed + (which === "inner" ? 911 : 127) + layerIndex * 131, 5.4, 2);
    const amplitude = (4 + 11 * roughness) * (which === "inner" ? 1 : 0.82);
    return Math.max(1, base + (broad - 0.5) * 2 * amplitude + (fine - 0.5) * 6 * roughness);
  }

  function sharedOuterSector(theta) {
    if (!sharedOuter?.innerSectors?.length) return null;
    let sector = sharedOuter.innerSectors.find((s) => theta >= s.startAngle - 1e-8 && theta <= s.endAngle + 1e-8);
    if (!sector) sector = sharedOuter.innerSectors[sharedOuter.innerSectors.length - 1];
    return sector;
  }

  function ringPoint(which, theta) {
    const r = ringRadius(which, theta);
    if (r < 1) return { x: cx, y: cy };
    return squarePointAtAngle(cx, cy, r, theta);
  }

  function sidePoint(index, t) {
    const theta = angles[index];
    t = clamp(t, 0, 1);
    const inner = ringPoint("inner", theta);
    const outer = ringPoint("outer", theta);
    if (t <= 0) return inner;
    if (t >= 1) {
      const parent = sharedOuterSector(theta);
      const shared = parent ? pathPointAtAngle(parent.points, parent.angles, theta) : null;
      return shared || outer;
    }
    const baseR = innerBase + (outerBase - innerBase) * t;
    const envelope = Math.sin(Math.PI * t);
    const domain = valueNoise(Math.cos(theta) * 2.7 + t * 1.4, Math.sin(theta) * 2.7 - t * 0.9, seed + layerIndex * 173 + 17);
    // 沿圆周采样的噪声必须周期化，否则最后一条闭合边会与第 0 州起始边不一致。
    const meander = circularNoise(theta + t * 0.72, seed + 401, 1.7, 3);
    const fine = circularNoise(theta - t * 0.38, seed + 887, 4.2, 2);
    const angleOffset = envelope * (
      (domain - 0.5) * 2 * Math.min(0.095, pitch * 0.28) * roughness
      + (meander - 0.5) * 2 * Math.min(0.065, pitch * 0.19) * roughness
      + (fine - 0.5) * Math.min(0.012, pitch * 0.04) * roughness
    );
    const wx = (circularNoise(theta + t * 0.46, seed + 121, 1.35, 3) - 0.5) * 2 * warpAmount * envelope;
    const wy = (circularNoise(theta - t * 0.39, seed + 257, 1.55, 3) - 0.5) * 2 * warpAmount * envelope;
    const angle = theta + angleOffset + wx / Math.max(80, baseR);
    const r = baseR + wy + (fine - 0.5) * 10 * roughness * envelope;
    const warped = r > 0 ? squarePointAtAngle(cx, cy, r, angle) : { x: cx, y: cy };
    // 共享外边界可能有地貌偏移；仅在端点附近收敛到该路径，保证相邻层完全贴合。
    if (sharedOuter && t > 0.82) {
      const blend = (t - 0.82) / 0.18;
      const target = pathPointAt(outer, t);
      if (target) {
        return {
          x: warped.x * (1 - blend) + target.x * blend,
          y: warped.y * (1 - blend) + target.y * blend,
        };
      }
    }
    return warped;
  }

  const sides = [];
  const affinityAmount = clamp(Number(project.boundaryAffinity ?? 70), 0, 100) / 100;
  for (let i = 0; i <= count; i++) {
    const previous = configs[(i - 1 + count) % count];
    const next = configs[i % count];
    const preferredKind = previous.barrier === next.barrier && ["river", "mountain"].includes(previous.barrier)
      ? previous.barrier
      : "either";
    const base = Array.from({ length: sideSteps + 1 }, (_, step) => sidePoint(i, step / sideSteps));
    sides[i] = affinityAmount > 0 && roughness > 0
      ? snapSideToLandform(base, seed + layerIndex * 173 + (i % count) * 31, affinityAmount, preferredKind, roughness)
      : base;
    // snap 的首尾不移动；再次强制锁定，避免浮点误差破坏共享边或世界四角。
    sides[i][0] = ringPoint("inner", angles[i]);
    sides[i][sideSteps] = ringPoint("outer", angles[i]);
  }

  return {
    cx,
    cy,
    angles,
    count,
    pitch,
    innerBase,
    outerBase,
    outerFixed,
    sharedOuter,
    roughness,
    ringRadius,
    ringPoint,
    sides,
    innerSectors,
    seed,
  };
}

function snapSideToLandform(path, seed, amount, preferredKind, roughness = 0.65) {
  if (path.length < 4 || amount <= 0 || roughness <= 0) return path;
  const maxOffset = 2 + 7 * roughness;
  const offsets = [-maxOffset, -maxOffset / 2, 0, maxOffset / 2, maxOffset];
  const m = offsets.length;
  const n = path.length;
  const costs = Array.from({ length: n }, () => new Array(m).fill(Infinity));
  const previous = Array.from({ length: n }, () => new Array(m).fill(-1));
  const candidates = path.map((p, i) => {
    const a = path[Math.max(0, i - 1)];
    const b = path[Math.min(n - 1, i + 1)];
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const len = Math.hypot(dx, dy) || 1;
    const nx = -dy / len;
    const ny = dx / len;
    return offsets.map((offset) => {
      const x = p.x + nx * offset;
      const y = p.y + ny * offset;
      const mountain = geomorphPotential(x, y, seed, "mountain");
      const river = geomorphPotential(x, y, seed, "river");
      const potential = preferredKind === "mountain" ? mountain : preferredKind === "river" ? river : Math.max(mountain, river);
      return { x, y, score: potential };
    });
  });
  for (let j = 0; j < m; j++) costs[0][j] = j === 2 ? 0 : Infinity;
  for (let i = 1; i < n; i++) {
    const endpoint = i === n - 1;
    for (let j = 0; j < m; j++) {
      if (endpoint && j !== 2) continue;
      let best = Infinity;
      let bestK = -1;
      for (let k = 0; k < m; k++) {
        const value = costs[i - 1][k] + Math.abs(offsets[j] - offsets[k]) * 0.22 + Math.abs(offsets[j]) * 0.012;
        if (value < best) { best = value; bestK = k; }
      }
      costs[i][j] = best - candidates[i][j].score * amount * 2.1;
      previous[i][j] = bestK;
    }
  }
  const chosen = new Array(n).fill(2);
  chosen[n - 1] = 2;
  for (let i = n - 1; i > 0; i--) chosen[i - 1] = previous[i][chosen[i]];
  return path.map((p, i) => i === 0 || i === n - 1 ? p : candidates[i][chosen[i]]);
}

function geomorphPotential(x, y, seed, kind) {
  if (kind === "mountain") {
    const ridge = 1 - Math.abs(2 * valueNoise(x / 115 + 19.2, y / 115 - 7.4, seed + 1709) - 1);
    const relief = valueNoise(x / 43 - 4.1, y / 43 + 12.7, seed + 233);
    return ridge * 0.72 + relief * 0.28;
  }
  const channel = 1 - Math.abs(2 * valueNoise(x / 155 - 11.3, y / 155 + 8.6, seed + 733) - 1);
  const detail = 1 - Math.abs(2 * valueNoise(x / 48 + 3.7, y / 48 - 15.1, seed + 281) - 1);
  return Math.pow(channel, 2.4) * 0.82 + detail * 0.18;
}

function optimizeInnerBoundaries(project, layout, configs, layerIndex, seed) {
  layout.innerSectors.length = 0;
  for (let index = 0; index < configs.length; index++) {
    const state = configs[index];
    const startAngle = layout.angles[index];
    const endAngle = layout.angles[index + 1];
    const count = Math.max(20, Math.ceil(Math.abs(endAngle - startAngle) * 46));
    const angles = layout.innerBase < 1 && configs.length === 1
      ? [startAngle, endAngle]
      : anglesWithSquareCorners(startAngle, endAngle, count);
    const base = angles.map((a) => layout.ringPoint("inner", a));
    const kind = state.barrier;
    const affinityAmount = kind === "none" ? 0 : clamp(Number(project.boundaryAffinity ?? 70), 0, 100) / 100;
    let points = base;
    let scores = base.map(() => 0);
    let chosen = base.map(() => 2);
    if (affinityAmount && (kind === "river" || kind === "mountain") && base.length > 2 && layout.innerBase >= 1) {
      const offsets = [-12, -6, 0, 6, 12];
      const n = base.length;
      const m = offsets.length;
      const costs = Array.from({ length: n }, () => new Array(m).fill(Infinity));
      const previous = Array.from({ length: n }, () => new Array(m).fill(-1));
      const affinity = base.map((p, i) => offsets.map((offset) => {
        const a = angles[i];
        const r = layout.ringRadius("inner", a) + offset;
        const q = squarePointAtAngle(layout.cx, layout.cy, r, a);
        return geomorphPotential(q.x, q.y, seed + layerIndex * 37, kind);
      }));

      for (let j = 0; j < m; j++) costs[0][j] = j === 2 ? 0 : Infinity;
      for (let i = 1; i < n; i++) {
        const endpoint = i === n - 1;
        for (let j = 0; j < m; j++) {
          if (endpoint && j !== 2) continue;
          const continuity = i === n - 1 ? 0 : 0.16;
          let best = Infinity;
          let bestK = -1;
          for (let k = 0; k < m; k++) {
            const transition = Math.abs(offsets[j] - offsets[k]) * continuity + Math.abs(offsets[j]) * 0.008;
            const value = costs[i - 1][k] + transition;
            if (value < best) { best = value; bestK = k; }
          }
          costs[i][j] = best - affinity[i][j] * affinityAmount * 3.4;
          previous[i][j] = bestK;
        }
      }
      chosen = new Array(n).fill(2);
      chosen[n - 1] = 2;
      for (let i = n - 1; i > 0; i--) chosen[i - 1] = previous[i][chosen[i]];
      points = base.map((p, i) => {
        if (i === 0 || i === n - 1) return p;
        const a = angles[i];
        const r = Math.max(1, layout.ringRadius("inner", a) + offsets[chosen[i]]);
        return squarePointAtAngle(layout.cx, layout.cy, r, a);
      });
      scores = points.map((p) => geomorphPotential(p.x, p.y, seed + layerIndex * 37, kind));
    }
    layout.innerSectors.push({
      stateId: state.id,
      startAngle,
      endAngle,
      angles,
      points,
      scores,
      offsets: chosen.map((j) => j === 2 ? 0 : [-12, -6, 0, 6, 12][j]),
    });
  }
}

function makeNaturalGeometry(project, layer, layerIndex, state, index, cx, cy, worldHalf, layout) {
  layout.cx = cx;
  layout.cy = cy;
  const startAngle = layout.angles[index];
  const endAngle = layout.angles[index + 1];
  const midAngle = (startAngle + endAngle) / 2;
  const fullDisk = layer.kind === "core" && layer.count === 1 && layout.innerBase < 1;
  const sector = layout.innerSectors[index];
  let inner = fullDisk ? [] : sector.points;
  let innerAngles = fullDisk ? [] : sector.angles;
  const innerScores = fullDisk ? [] : sector.scores;
  const sharedPath = sharedOuterPathForSector(layout.sharedOuter, startAngle, endAngle);
  let outer;
  let outerAngles;
  if (sharedPath) {
    outer = sharedPath.points;
    outerAngles = sharedPath.angles;
  } else {
    const outerSteps = Math.max(22, Math.ceil((endAngle - startAngle) * 48));
    outerAngles = anglesWithSquareCorners(startAngle, endAngle, outerSteps);
    outer = outerAngles.map((a) => layout.ringPoint("outer", a));
  }
  const startSide = layout.sides[index];
  const endSide = layout.sides[index + 1];
  const polygon = [];
  appendPath(polygon, outer);
  if (!fullDisk) {
    appendPath(polygon, [...endSide].reverse(), true);
    appendPath(polygon, [...inner].reverse(), true);
    appendPath(polygon, startSide, true);
  }
  if (polygon.length > 1) {
    const first = polygon[0];
    const last = polygon[polygon.length - 1];
    if (Math.abs(first.x - last.x) < 1e-7 && Math.abs(first.y - last.y) < 1e-7) polygon.pop();
  }

  function sample(u, t) {
    const angle = startAngle + (endAngle - startAngle) * u;
    if (fullDisk) {
      const r = layout.outerBase * (0.25 + t * 0.65);
      return squarePointAtAngle(cx, cy, r, angle);
    }
    // 先按角度取内外环，再沿径向插值；直接连接两侧边在宽扇区会形成内切弦。
    const innerPoint = pathPointAtAngle(inner, innerAngles, angle);
    const outerPoint = pathPointAtAngle(outer, outerAngles, angle);
    if (innerPoint && outerPoint) {
      return {
        x: innerPoint.x + (outerPoint.x - innerPoint.x) * t,
        y: innerPoint.y + (outerPoint.y - innerPoint.y) * t,
      };
    }
    const r = layout.ringRadius("inner", angle) + (layout.ringRadius("outer", angle) - layout.ringRadius("inner", angle)) * t;
    return squarePointAtAngle(cx, cy, r, angle);
  }

  const anchor = fullDisk ? { x: cx, y: cy } : sample(0.5, 0.48);
  const hue = (LAYER_HUES[layerIndex] + index * 4.5) % 360;
  const light = (layer.kind === "core" ? 39 : 34) + (index % 3) * 2;
  const rgb = hslToRgb(hue, layer.kind === "spawn" ? 24 : 20, light);
  return {
    anchor,
    centroid: anchor,
    innerRadius: layout.innerBase,
    outerRadius: layout.outerBase,
    innerHalfExtent: layout.innerBase,
    outerHalfExtent: layout.outerBase,
    outerCircumradius: layout.outerBase * Math.SQRT2,
    ringShape: "square",
    startAngle,
    endAngle,
    midAngle,
    midRadius: (layout.innerBase + layout.outerBase) / 2,
    fullDisk,
    polygon,
    sampleStatePoint: sample,
    boundaries: { outer, inner, start: startSide, end: endSide, innerScores },
    boundaryModel: "natural",
    boundaryKind: state.barrier,
    color: `hsl(${hue} 24% ${light}%)`,
    rgb,
  };
}

function makeGeometry(project, layer, layerIndex, state, index, cx, cy, worldRadius, seed, layout, band, angles) {
  if (project.boundaryStyle === "geometric") {
    return makeGeometricGeometry(project, layer, layerIndex, state, index, cx, cy, worldRadius, band, angles);
  }
  return makeNaturalGeometry(project, layer, layerIndex, state, index, cx, cy, worldRadius, layout);
}

function makeGeometricGeometry(project, layer, layerIndex, state, index, cx, cy, worldRadius, band, angles) {
  const innerRadius = band.inner;
  const outerRadius = band.outer;
  const startAngle = angles[index];
  const endAngle = angles[index + 1];
  const midAngle = (startAngle + endAngle) / 2;
  const fullDisk = innerRadius < 1 && layer.count === 1;
  const polygon = [];
  const outerSteps = Math.max(8, Math.ceil(Math.abs(endAngle - startAngle) * 22));
  const outerAngles = anglesWithSquareCorners(startAngle, endAngle, outerSteps);
  for (const angle of outerAngles) polygon.push(squarePointAtAngle(cx, cy, outerRadius, angle));
  if (!fullDisk) {
    const innerSteps = Math.max(5, Math.ceil(Math.abs(endAngle - startAngle) * 18));
    const innerAngles = anglesWithSquareCorners(startAngle, endAngle, innerSteps);
    for (let i = innerAngles.length - 1; i >= 0; i--) {
      polygon.push(squarePointAtAngle(cx, cy, innerRadius, innerAngles[i]));
    }
  }
  const anchor = layer.kind === "core" && layer.count === 1
    ? { x: cx, y: cy }
    : squarePointAtAngle(cx, cy, (innerRadius + outerRadius) / 2, midAngle);
  const hue = (LAYER_HUES[layerIndex] + index * 4.5) % 360;
  const light = (layer.kind === "core" ? 39 : 34) + (index % 3) * 2;
  const rgb = hslToRgb(hue, layer.kind === "spawn" ? 24 : 20, light);
  return {
    anchor,
    centroid: anchor,
    innerRadius,
    outerRadius,
    innerHalfExtent: innerRadius,
    outerHalfExtent: outerRadius,
    outerCircumradius: outerRadius * Math.SQRT2,
    ringShape: "square",
    startAngle,
    endAngle,
    midAngle,
    midRadius: (innerRadius + outerRadius) / 2,
    fullDisk,
    polygon,
    color: `hsl(${hue} 24% ${light}%)`,
    rgb,
  };
}

function angleInState(angle, geometry) {
  if (geometry.fullDisk) return true;
  if (Math.abs(geometry.endAngle - geometry.startAngle) >= TAU - 1e-7) return true;
  const a = normAngle(angle);
  const start = normAngle(geometry.startAngle);
  const end = normAngle(geometry.endAngle);
  if (start <= end) return a >= start && a <= end;
  return a >= start || a <= end;
}

export function stateContains(state, x, y, cx, cy) {
  if (state.boundaryModel === "natural") {
    return state.scanlines ? insideScanlines(state, x, y) : pointInPolygon(x, y, state.polygon);
  }
  const dx = x - cx;
  const dy = y - cy;
  const squareDepth = Math.max(Math.abs(dx), Math.abs(dy));
  if (squareDepth < state.innerRadius - 0.75 || squareDepth > state.outerRadius + 0.75) return false;
  return angleInState(Math.atan2(dy, dx), state);
}

function polygonBounds(polygon, worldSize) {
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  for (const p of polygon) {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  return {
    minX: Math.max(0, Math.floor(minX) - 1),
    minY: Math.max(0, Math.floor(minY) - 1),
    maxX: Math.min(worldSize - 1, Math.ceil(maxX) + 1),
    maxY: Math.min(worldSize - 1, Math.ceil(maxY) + 1),
  };
}

function lineCells(x0, y0, x1, y1) {
  const cells = [];
  let x = Math.round(x0);
  let y = Math.round(y0);
  const ex = Math.round(x1);
  const ey = Math.round(y1);
  const dx = Math.abs(ex - x);
  const sx = x < ex ? 1 : -1;
  const dy = -Math.abs(ey - y);
  const sy = y < ey ? 1 : -1;
  let err = dx + dy;
  for (let guard = 0; guard < 5000; guard++) {
    cells.push({ x, y });
    if (x === ex && y === ey) break;
    const e2 = 2 * err;
    if (e2 >= dy) { err += dy; x += sx; }
    if (e2 <= dx) { err += dx; y += sy; }
  }
  return cells;
}

function distanceSq(a, b) {
  return (a.x - b.x) ** 2 + (a.y - b.y) ** 2;
}

function chooseCityPoint(state, geometry, rng, occupied, isCapital) {
  if (isCapital) return { ...geometry.anchor };
  const span = geometry.endAngle - geometry.startAngle;
  const depth = geometry.outerRadius - geometry.innerRadius;
  for (let attempt = 0; attempt < 90; attempt++) {
    let q;
    if (geometry.boundaryModel === "natural") {
      q = geometry.sampleStatePoint(0.18 + rng() * 0.64, 0.30 + rng() * 0.48);
    } else {
      const angle = geometry.startAngle + span * (0.16 + rng() * 0.68);
      const radius = geometry.innerRadius + depth * (0.20 + rng() * 0.65);
      q = squarePointAtAngle(geometry.worldCx, geometry.worldCy, radius, angle);
    }
    q = { x: Math.round(q.x), y: Math.round(q.y) };
    if (q.x < 2 || q.y < 2 || q.x >= WORLD_SIZE - 2 || q.y >= WORLD_SIZE - 2) continue;
    const margin = isCapital ? 2 : 0;
    let footprintInside = true;
    for (let dy = -margin; dy <= margin && footprintInside; dy++) {
      for (let dx = -margin; dx <= margin; dx++) {
        if (!stateContains(geometry, q.x + dx + 0.5, q.y + dy + 0.5, geometry.worldCx, geometry.worldCy)) {
          footprintInside = false;
          break;
        }
      }
    }
    if (!footprintInside) continue;
    if (occupied.some((o) => distanceSq(o, q) < 11 * 11)) continue;
    return q;
  }
  return { ...geometry.anchor };
}

function asciiBytes(bytes) {
  const chunks = [];
  const chunkSize = 32768;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    chunks.push(String.fromCharCode(...bytes.subarray(i, i + chunkSize)));
  }
  return chunks.join("");
}

/**
 * 生成完整世界。所有坐标均为 Godot 使用的 0..1249；
 * 地形串导出时再映射到服务端的 x+1/y+1 与 1251 步长。
 */
export function generateMap(inputProject) {
  const project = structuredClone(inputProject);
  syncStates(project);
  const enabled = project.states.filter((s) => s.enabled !== false);
  if (!enabled.length) throw new Error("至少需要启用一个州");
  if (!project.cityLevels?.length) throw new Error("至少需要一个城池等级样式");

  const seed = normalizeSeed(project.seed);
  const rng = mulberry32(seed);
  const worldSize = WORLD_SIZE;
  const cx = worldSize / 2;
  const cy = worldSize / 2;
  const worldHalf = worldSize / 2;
  const worldRadius = worldHalf; // 兼容旧字段；新几何中表示方形半边长。
  const stateByCell = new Int16Array(worldSize * worldSize);
  stateByCell.fill(-1);
  const typeByCell = new Uint8Array(worldSize * worldSize);
  const levelByCell = new Uint8Array(worldSize * worldSize);
  const featureByCell = new Uint8Array(worldSize * worldSize); // 0 普通 1 道路 2 河流 3 山体 4 城区 5 关隘
  const states = [];
  const radialBands = new Map(computeRadialBands(project, worldRadius).map((b) => [b.layerId, b]));
  const layerAngles = new Map();
  project.layers.forEach((layer) => {
    const configs = project.states.filter((s) => s.layerId === layer.id).sort((a, b) => Number(a.id.split("-S")[1]) - Number(b.id.split("-S")[1]));
    layerAngles.set(layer.id, computeLayerAngles(configs));
  });
  const naturalLayouts = new Map();
  if (project.boundaryStyle !== "geometric") {
    let previousLayout = null;
    project.layers.forEach((layer, layerIndex) => {
      const configs = project.states
        .filter((s) => s.layerId === layer.id)
        .sort((a, b) => Number(a.id.split("-S")[1]) - Number(b.id.split("-S")[1]));
      const layout = buildNaturalLayout(
        project, layer, layerIndex, cx, cy, worldHalf,
        seed + layerIndex * 7919, radialBands.get(layer.id), previousLayout,
      );
      optimizeInnerBoundaries(project, layout, configs, layerIndex, layout.seed);
      naturalLayouts.set(layer.id, layout);
      previousLayout = layout;
    });
  }

  project.layers.forEach((layer, layerIndex) => {
    const layout = naturalLayouts.get(layer.id);
    const band = radialBands.get(layer.id);
    const angles = layerAngles.get(layer.id);
    project.states.filter((s) => s.layerId === layer.id).forEach((config) => {
      const index = Number(config.id.split("-S")[1]) - 1;
      const stateIndex = states.length;
      const geometry = makeGeometry(project, layer, layerIndex, config, index, cx, cy, worldRadius, seed, layout, band, angles);
      geometry.worldCx = cx;
      geometry.worldCy = cy;
      const state = {
        ...structuredClone(config),
        stateIndex,
        layerIndex,
        kind: layer.kind,
        ...geometry,
        bbox: polygonBounds(geometry.polygon, worldSize),
        cityIds: [],
        gateIds: [],
        barrierPaths: [],
      };
      if (state.boundaryModel === "natural") state.scanlines = buildScanlines(state.polygon, state.bbox);
      states.push(state);
      if (!state.enabled) return;
      for (let y = state.bbox.minY; y <= state.bbox.maxY; y++) {
        for (let x = state.bbox.minX; x <= state.bbox.maxX; x++) {
          if (!stateContains(state, x + 0.5, y + 0.5, cx, cy)) continue;
          paintStateCell(state, x, y);
        }
      }
    });
  });

  function paintStateCell(state, x, y) {
    const idx = y * worldSize + x;
    const stateIndex = state.stateIndex;
    stateByCell[idx] = stateIndex;
    const types = state.landTypes?.length ? state.landTypes : [{ levels: [{ level: 1 }] }];
    const n = valueNoise(x / 34, y / 34, seed + state.layerIndex * 97);
    const n2 = valueNoise(x / 11 + 40, y / 11 - 17, seed + 313);
    const typeIndex = Math.min(types.length - 1, Math.floor(clamp(n * 0.82 + n2 * 0.18, 0, 0.99999) * types.length));
    const levels = types[typeIndex]?.levels?.length ? types[typeIndex].levels : [{ level: 1 }];
    const radius = Math.max(Math.abs(x + 0.5 - cx), Math.abs(y + 0.5 - cy));
    const radial = state.outerRadius > state.innerRadius
      ? clamp((radius - state.innerRadius) / (state.outerRadius - state.innerRadius), 0, 1)
      : 0.5;
    const patch = hash2(Math.floor(x / 5), Math.floor(y / 5), seed + stateIndex * 131);
    const levelRoll = clamp((1 - radial) * 0.58 + patch * 0.58, 0, 0.999);
    const levelDef = levels[Math.min(levels.length - 1, Math.floor(levelRoll * levels.length))];
    typeByCell[idx] = typeIndex;
    levelByCell[idx] = clamp(int(levelDef.level, 1, 1, 9), 1, 9);
  }

  // 三条折线交汇处可能有不足一个像素的扫描线空洞。仅在所有州启用时，
  // 用周围至少 4 个已归属格的多数州补齐；停用州形成的区域不填补。
  if (states.every((s) => s.enabled)) {
    for (let y = 0; y < worldSize; y++) {
      for (let x = 0; x < worldSize; x++) {
        const idx = y * worldSize + x;
        if (stateByCell[idx] >= 0) continue;
        const votes = new Map();
        let neighbors = 0;
        for (let oy = -1; oy <= 1; oy++) {
          for (let ox = -1; ox <= 1; ox++) {
            if (!ox && !oy) continue;
            const nx = x + ox, ny = y + oy;
            if (nx < 0 || ny < 0 || nx >= worldSize || ny >= worldSize) continue;
            const id = stateByCell[ny * worldSize + nx];
            if (id < 0) continue;
            neighbors++;
            votes.set(id, (votes.get(id) || 0) + 1);
          }
        }
        if (neighbors < 4) continue;
        const winner = [...votes.entries()].sort((a, b) => b[1] - a[1] || a[0] - b[0])[0]?.[0];
        if (winner !== undefined) paintStateCell(states[winner], x, y);
      }
    }
  }

  const cities = [];
  const gates = [];
  const resourceNodes = [];
  const roads = [];
  const cityByState = new Map();
  const gateByState = new Map();

  function addCity(state, p, kind, level, isCapital) {
    p = { x: Math.round(p.x), y: Math.round(p.y) };
    const id = `${kind === "capital" ? "C" : "T"}-${state.id}-${String(cities.length + 1).padStart(3, "0")}`;
    const footprint = kind === "capital" ? 5 : kind === "regionCity" ? 3 : 1;
    const city = {
      id,
      stateId: state.id,
      layerId: state.layerId,
      kind,
      level: int(level, 1, 1, 10),
      x: p.x,
      y: p.y,
      wid: widOf(p.x, p.y),
      footprint,
      isCapital,
      name: isCapital ? `${state.name}·州城` : `${state.name}·${level}级城`,
      asset: project.cityLevels[Math.min(9, Math.max(0, level - 1))]?.asset || "builtin:city-stone",
      scale: project.cityLevels[Math.min(9, Math.max(0, level - 1))]?.scale || 1,
    };
    cities.push(city);
    state.cityIds.push(id);
    return city;
  }

  // 城池：每州第一座为州城，其余按等级区间 deterministic 摆放。
  for (const state of states.filter((s) => s.enabled)) {
    const list = [];
    const count = Math.max(1, int(state.cityCount, 3, 1, 12));
    const minLevel = int(state.levelMin, 1, 1, 10);
    const maxLevel = Math.max(minLevel, int(state.levelMax, 10, 1, 10));
    for (let i = 0; i < count; i++) {
      const p = chooseCityPoint(state, state, rng, list, i === 0);
      const level = i === 0 ? maxLevel : minLevel + Math.floor(rng() * (maxLevel - minLevel + 1));
      const kind = state.kind === "core" && i === 0 ? "capital" : i === 0 ? "regionCity" : "city";
      const city = addCity(state, p, kind, level, i === 0);
      list.push(p);
    }
    cityByState.set(state.id, list.map((p) => cities.find((c) => c.x === p.x && c.y === p.y && c.stateId === state.id)).filter(Boolean));
  }

  // 关卡与隔离带：共用内侧自然边界折线；关口优先选择低脊线/低水流出口。
  for (const state of states.filter((s) => s.enabled && !s.fullDisk)) {
    const count = int(state.passCount, 0, 0, 8);
    const stateGates = [];
    const span = state.endAngle - state.startAngle;
    const pathLength = Math.max(32, Math.ceil(Math.abs(span) * 46));
    let boundaryPath;
    let boundaryScores;
    if (state.boundaryModel === "natural" && state.boundaries?.inner?.length > 2) {
      boundaryPath = state.boundaries.inner;
      boundaryScores = state.boundaries.innerScores || boundaryPath.map(() => 0.5);
    } else {
      boundaryPath = Array.from({ length: pathLength + 1 }, (_, i) => {
        const angle = state.startAngle + (span * i) / pathLength;
        return squarePointAtAngle(cx, cy, state.innerRadius, angle);
      });
      boundaryScores = boundaryPath.map((p) => geomorphPotential(p.x, p.y, seed + state.layerIndex * 37, state.barrier));
    }
    const n = boundaryPath.length;
    const usedIndices = [];
    for (let i = 0; i < count; i++) {
      const target = ((i + 0.5) / count) * (n - 1);
      const radiusWindow = Math.max(4, Math.floor((n - 1) / count * 0.34));
      const from = Math.max(1, Math.floor(target - radiusWindow));
      const to = Math.min(n - 2, Math.ceil(target + radiusWindow));
      let bestIndex = Math.round(target);
      let bestCost = Infinity;
      for (let j = from; j <= to; j++) {
        if (usedIndices.some((k) => Math.abs(k - j) < 3)) continue;
        const passageCost = Number(boundaryScores[j] || 0) * 1.15;
        const spacingCost = Math.abs(j - target) / Math.max(1, radiusWindow) * 0.24;
        const cost = passageCost + spacingCost;
        if (cost < bestCost) { bestCost = cost; bestIndex = j; }
      }
      usedIndices.push(bestIndex);
      const raw = boundaryPath[bestIndex];
      const p = { x: clamp(Math.round(raw.x), 1, worldSize - 2), y: clamp(Math.round(raw.y), 1, worldSize - 2) };
      const angle = Math.atan2(p.y - cy, p.x - cx);
      const level = clamp(9 - state.layerIndex * 2, 3, 9);
      const gate = {
        id: `G-${state.id}-${String(i + 1).padStart(2, "0")}`,
        stateId: state.id,
        layerId: state.layerId,
        x: p.x,
        y: p.y,
        wid: widOf(p.x, p.y),
        level,
        kind: "gate",
        footprint: 1,
        name: `${state.name}·${i + 1}号${state.barrier === "river" ? "渡口" : state.barrier === "mountain" ? "山口" : "关"}`,
        asset: "builtin:city-stone",
        scale: 0.82,
        angle,
        boundaryT: bestIndex / (n - 1),
        boundaryIndex: bestIndex,
        passageKind: state.barrier === "river" ? "riverCrossing" : state.barrier === "mountain" ? "mountainPass" : "gate",
        geomorphScore: Number(boundaryScores[bestIndex] || 0),
      };
      gates.push(gate);
      state.gateIds.push(gate.id);
      stateGates.push(gate);
      for (let yy = p.y - 1; yy <= p.y + 1; yy++) {
        for (let xx = p.x - 1; xx <= p.x + 1; xx++) {
          if (xx >= 0 && yy >= 0 && xx < worldSize && yy < worldSize) featureByCell[yy * worldSize + xx] = 5;
        }
      }
    }
    gateByState.set(state.id, stateGates);

    if (state.barrier !== "river" && state.barrier !== "mountain") continue;
    const sortedGates = [...stateGates].sort((a, b) => a.boundaryIndex - b.boundaryIndex);
    const gap = Math.max(3, Math.round(n * 0.045));
    const intervals = [];
    let cursor = 0;
    for (const gate of sortedGates) {
      const end = gate.boundaryIndex - gap;
      if (end > cursor + 1) intervals.push([cursor, end]);
      cursor = gate.boundaryIndex + gap;
    }
    if (n - 1 > cursor + 1) intervals.push([cursor, n - 1]);

    for (const [from, to] of intervals) {
      if (to <= from) continue;
      const path = boundaryPath.slice(from, to + 1).map((p) => ({ x: Math.round(p.x), y: Math.round(p.y) }));
      const halfWidth = state.barrierDensity > 80 ? 2 : state.barrierDensity > 42 ? 1 : 0;
      for (const p of path) {
        for (let oy = -halfWidth; oy <= halfWidth; oy++) {
          for (let ox = -halfWidth; ox <= halfWidth; ox++) {
            const x = p.x + ox;
            const y = p.y + oy;
            if (x < 0 || y < 0 || x >= worldSize || y >= worldSize) continue;
            if (stateGates.some((g) => distanceSq(g, { x, y }) < 20)) continue;
            featureByCell[y * worldSize + x] = state.barrier === "river" ? 2 : 3;
          }
        }
      }
      state.barrierPaths.push({
        kind: state.barrier,
        points: path,
        fromT: from / (n - 1),
        toT: to / (n - 1),
        asset: state.barrier === "river" ? state.riverAsset : state.mountainAsset,
      });
    }
  }

  // 道路：州城连接本州所有城池和关卡，再通过一个关卡连接相邻内层州。
  let roadSeq = 0;
  const addRoad = (state, from, to, kind) => {
    if (!project.autoRoads) return null;
    if (!from || !to) return null;
    const cells = lineCells(from.x, from.y, to.x, to.y);
    const roadWidth = int(project.roadWidth, 1, 1, 3);
    for (const p of cells) {
      const offsets = roadWidth === 1 ? [[0, 0]] : roadWidth === 2
        ? [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]]
        : [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [1, -1], [-1, 1], [-1, -1]];
      for (const [ox, oy] of offsets) {
        const x = p.x + ox;
        const y = p.y + oy;
        if (x < 0 || y < 0 || x >= worldSize || y >= worldSize) continue;
        const idx = y * worldSize + x;
        if (featureByCell[idx] === 2 || featureByCell[idx] === 3) continue;
        if (featureByCell[idx] !== 5) featureByCell[idx] = 1;
      }
    }
    const road = {
      id: `R-${String(++roadSeq).padStart(4, "0")}`,
      stateId: state.id,
      kind,
      from: { id: from.id || null, x: from.x, y: from.y },
      to: { id: to.id || null, x: to.x, y: to.y },
      points: cells,
      fromStateId: state.id,
      toStateId: to.stateId || state.id,
      asset: project.roadAsset,
      width: roadWidth,
    };
    roads.push(road);
    return road;
  };

  const enabledStates = states.filter((s) => s.enabled);
  for (const state of enabledStates) {
    const stateCities = cities.filter((c) => c.stateId === state.id);
    const hub = stateCities[0];
    for (const city of stateCities.slice(1)) addRoad(state, hub, city, "city");
    const stateGates = gates.filter((g) => g.stateId === state.id);
    for (const gate of stateGates) addRoad(state, hub, gate, "gate");
  }

  // 每个州连接到更深一层最近角度的州城；若中间层被禁用则继续向内寻找。
  for (const state of enabledStates.filter((s) => !s.fullDisk)) {
    const stateGates = gates.filter((g) => g.stateId === state.id);
    if (!stateGates.length) continue;
    const candidates = enabledStates
      .filter((s) => s.layerIndex > state.layerIndex)
      .sort((a, b) => a.layerIndex - b.layerIndex);
    if (!candidates.length) continue;
    const nearestLayer = candidates[0].layerIndex;
    const parentStates = candidates.filter((s) => s.layerIndex === nearestLayer);
    const gate = stateGates.reduce((best, g) => Math.abs(g.angle - state.midAngle) < Math.abs(best.angle - state.midAngle) ? g : best, stateGates[0]);
    let target = null;
    let bestDistance = Infinity;
    for (const parent of parentStates) {
      const parentCity = cities.find((c) => c.stateId === parent.id);
      if (!parentCity) continue;
      const d = Math.abs(Math.atan2(Math.sin(parent.midAngle - gate.angle), Math.cos(parent.midAngle - gate.angle))) + parent.layerIndex * 0.0001;
      if (d < bestDistance) { bestDistance = d; target = parentCity; }
    }
    if (target) addRoad(state, gate, target, "layerLink");
  }

  // 城区最后覆盖路面，保证城池轮廓清楚。
  for (const city of cities) {
    const radius = city.footprint === 5 ? 2 : city.footprint === 3 ? 1 : 0;
    for (let y = city.y - radius; y <= city.y + radius; y++) {
      for (let x = city.x - radius; x <= city.x + radius; x++) {
        if (x < 0 || y < 0 || x >= worldSize || y >= worldSize) continue;
        featureByCell[y * worldSize + x] = 4;
      }
    }
  }

  // 服务端地形字符串：1251²，前 1250×1250 对应本工具的 0..1249。
  const resourceBytes = new Uint8Array(TERRAIN_LENGTH).fill(71); // 'G' = 11 级
  const terrainBytes = new Uint8Array(TERRAIN_LENGTH).fill(97); // 普通 ASCII，非水面
  const decoBytes = new Uint8Array(TERRAIN_LENGTH).fill(97);
  const landCounts = {};
  const layerAreas = {};
  let waterCells = 0;
  let mountainCells = 0;
  let roadCells = 0;
  let stateCells = 0;
  for (const state of states) {
    if (!state.enabled) continue;
    let cells = 0;
    for (let y = state.bbox.minY; y <= state.bbox.maxY; y++) {
      for (let x = state.bbox.minX; x <= state.bbox.maxX; x++) {
        if (stateByCell[y * worldSize + x] === state.stateIndex) cells++;
      }
    }
    state.areaCells = cells;
    if (!layerAreas[state.layerId]) layerAreas[state.layerId] = { total: 0, count: 0, average: 0, min: Infinity, max: 0 };
    const summary = layerAreas[state.layerId];
    summary.total += cells;
    summary.count++;
    summary.min = Math.min(summary.min, cells);
    summary.max = Math.max(summary.max, cells);
  }
  for (const summary of Object.values(layerAreas)) {
    summary.average = Math.round(summary.total / Math.max(1, summary.count));
    if (!Number.isFinite(summary.min)) summary.min = 0;
  }

  for (let y = 0; y < worldSize; y++) {
    for (let x = 0; x < worldSize; x++) {
      const idx = y * worldSize + x;
      const serverIdx = x * TERRAIN_STRIDE + y;
      const stateIndex = stateByCell[idx];
      let cellType = null;
      let cellLevel = 1;
      let cellCode = 11;
      if (stateIndex >= 0) {
        stateCells++;
        const state = states[stateIndex];
        const type = state.landTypes?.[typeByCell[idx]];
        const level = levelByCell[idx] || 1;
        const resource = type?.resource || 1;
        const code = resourceCode(level, resource);
        cellType = type;
        cellLevel = level;
        cellCode = code;
        const key = `${type?.name || "荒地"} · Lv.${level}`;
        landCounts[key] = (landCounts[key] || 0) + 1;
      }
      const feature = featureByCell[idx];
      if (feature === 2 || feature === 3 || feature === 4 || feature === 5) {
        // 特殊地形和城池占格不作为可占领资源地导出。
        resourceBytes[serverIdx] = CODE_CHARS[32].charCodeAt(0);
      } else if (stateIndex >= 0) {
        resourceBytes[serverIdx] = codeToChar(cellCode).charCodeAt(0);
        const density = clamp(Number(project.resourceNodeDensity ?? 0.5), 0, 10) / 100;
        if (density > 0 && feature !== 1 && hash2(x, y, seed + 991) < density) {
          const state = states[stateIndex];
          resourceNodes.push({
            id: `N-${state.id}-${resourceNodes.length + 1}`,
            stateId: state.id,
            layerId: state.layerId,
            x,
            y,
            wid: widOf(x, y),
            landTypeId: cellType?.id || null,
            landType: cellType?.name || "荒地",
            resource: cellType?.resource || 1,
            level: cellLevel,
            resourceCode: cellCode,
            resourceChar: codeToChar(cellCode),
            suggestedCityType: 9,
            param: null,
            paramNote: "原版 param 主要为 71001/72002 外观组；等级由 terrain_resource 推导，转换时需按区域规则选择。",
            asset: cellType?.levels?.find((l) => l.level === cellLevel)?.asset || null,
          });
        }
      }
      if (feature === 2) {
        terrainBytes[serverIdx] = 90; // Z -> TerrainAll 10 -> isWater；方形世界外不再有圆形外海。
        waterCells++;
      }
      if (feature === 3) {
        decoBytes[serverIdx] = 90; // Z -> Deco 10 -> isMountain
        mountainCells++;
      }
      if (feature === 1) roadCells++;
    }
  }

  const terrain = {
    stride: TERRAIN_STRIDE,
    length: TERRAIN_LENGTH,
    indexFormula: "(serverX - 1) * 1251 + (serverY - 1); serverX=x+1, serverY=y+1",
    resource: asciiBytes(resourceBytes),
    terrainAll: asciiBytes(terrainBytes),
    terrainDeco: asciiBytes(decoBytes),
    encoding: {
      ordinaryTerrain: "a",
      waterTerrainAll: "Z (TerrainConfig 10)",
      mountainDeco: "Z (DecoData 10)",
      resourceDefault: "G (resource code 11)",
    },
  };

  const stats = {
    states: enabled.length,
    allStates: states.length,
    cities: cities.length,
    gates: gates.length,
    mountainPasses: gates.filter((g) => g.passageKind === "mountainPass").length,
    riverCrossings: gates.filter((g) => g.passageKind === "riverCrossing").length,
    resourceNodes: resourceNodes.length,
    roads: roads.length,
    roadCells,
    stateCells,
    waterCells,
    mountainCells,
    landCounts,
    layerAreas,
  };

  return {
    project,
    seed,
    cx,
    cy,
    worldRadius,
    worldShape: "square-iso-diamond",
    worldBounds: { minX: 0, minY: 0, maxX: worldSize - 1, maxY: worldSize - 1, halfExtent: worldHalf },
    states,
    cities,
    gates,
    resourceNodes,
    roads,
    stateByCell,
    typeByCell,
    levelByCell,
    featureByCell,
    terrain,
    stats,
  };
}

function bboxWid(bbox) {
  return {
    left_down_wid: widOf(bbox.minX, bbox.minY),
    right_up_wid: widOf(bbox.maxX, bbox.maxY),
  };
}

function worldRowBase(wid, type, region) {
  return {
    wid,
    city_type: type,
    param: 0,
    facade: "",
    region,
    name: "",
    userid: 0,
    union_id: 0,
    durability_cur: 0,
    durability_max: 0,
    durability_time: 0,
    protect_end_time: 0,
    end_time: 0,
    belong_city: 0,
    state: 0,
    description: "",
    guard_end_time: 0,
  };
}

/**
 * 展开城池占格。注意原版 5×5 的中心是 type=8 郡城，不是 type=6；
 * type=6 王城在原表中是单格。这里的 param 仅为建议值，尚未做 facade/名称映射。
 */
export function buildWorldRows(result, regionByState = new Map()) {
  const rows = [];
  for (const city of [...result.cities, ...result.gates]) {
    const region = regionByState.get(city.stateId) || 0;
    const centerType = city.kind === "gate" ? 8 : city.kind === "capital" ? 8 : city.kind === "regionCity" ? 8 : 7;
    const radius = city.footprint === 5 ? 2 : city.footprint === 3 ? 1 : 0;
    const centerWid = city.wid;
    for (let dy = -radius; dy <= radius; dy++) {
      for (let dx = -radius; dx <= radius; dx++) {
        const x = city.x + dx;
        const y = city.y + dy;
        const isCenter = dx === 0 && dy === 0;
        const type = isCenter ? centerType : 7;
        const wid = widOf(x, y);
        const row = worldRowBase(wid, type, region);
        row.param = type === 6 ? 70000 + city.level : type === 8 ? (city.kind === "capital" ? 10000 + city.level * 10 : 20000 + city.level) : 80000 + city.level;
        row.name = isCenter ? city.name : "";
        row.description = isCenter ? `generated:${city.id}` : "";
        row.durability_max = type === 8 ? (city.kind === "capital" ? 160000 : 25000) : 100;
        row.belong_city = isCenter ? 0 : centerWid;
        row.x = x;
        row.y = y;
        row.level = city.level;
        row.footprint = city.footprint;
        row.stateId = city.stateId;
        row.centerWid = centerWid;
        row.generatedCityId = city.id;
        row.conversionStatus = "suggested-unverified";
        rows.push(row);
      }
    }
  }
  return rows;
}

export function buildRegionRows(result) {
  return result.states.filter((s) => s.enabled).map((state, index) => {
    const box = bboxWid(state.bbox);
    return {
      exportId: index + 1,
      region_id: index + 1,
      stateId: state.id,
      name: state.name,
      show_name: state.name,
      description: `${state.layerId} generated state`,
      born: state.kind === "spawn" ? 1 : 0,
      priority: state.layerIndex + 1,
      adjacent_region: "",
      anchor_wid: widOf(state.anchor.x, state.anchor.y),
      radius: Math.round(state.outerRadius),
      outerCircumradius: Math.round(state.outerCircumradius ?? state.outerRadius * Math.SQRT2),
      halfExtent: Math.round(state.outerHalfExtent ?? state.outerRadius),
      ringShape: "square",
      areaCells: state.areaCells || null,
      ...box,
      x: state.anchor.x,
      y: state.anchor.y,
      anchor: state.anchor,
      innerRadius: state.innerRadius,
      outerRadius: state.outerRadius,
    };
  });
}

export function usedAssetIds(value, found = new Set()) {
  if (typeof value === "string") {
    if (value.startsWith("builtin:") || value.startsWith("upload:")) found.add(value);
  } else if (Array.isArray(value)) {
    for (const item of value) usedAssetIds(item, found);
  } else if (value && typeof value === "object") {
    for (const item of Object.values(value)) usedAssetIds(item, found);
  }
  return found;
}

/** 生成可转换中间格式；不会直接覆盖服务端数据表或二进制。 */
export function buildExport(project, result, options = {}) {
  const { assets = [], embedImages = true, includeTerrain = true } = options;
  const used = usedAssetIds(project);
  const assetManifest = assets.filter((a) => used.has(a.id)).map((a) => ({
    id: a.id,
    name: a.name,
    category: a.category,
    width: a.width || null,
    height: a.height || null,
    ...(embedImages && a.dataUrl ? { dataUrl: a.dataUrl } : {}),
  }));
  const regions = buildRegionRows(result);
  const regionByState = new Map(regions.map((r) => [r.stateId, r.region_id]));
  const worldCityRows = buildWorldRows(result, regionByState);
  return {
    schema: MAP_SCHEMA,
    exportedAt: new Date().toISOString(),
    generator: "tools/world-map-studio",
    project: structuredClone(project),
    coordinateSystem: {
      tile: "Godot/iso_map.gd, x/y = 0..1249",
      wid: "x * 10000 + y",
      serverTerrain: "x+1/y+1, stride 1251, index=(x)*1251+y for Godot x/y",
      projection: "screenX=(x-y)*zoom; screenY=(x+y)*zoom/2",
      worldShape: "square-iso-diamond",
      outerBounds: result.worldBounds,
      note: "1250×1250 方形全部归属州域，等距投影为完整菱形；radius 保留为环带半边长建议值，不是外接圆半径。这是新布局，不是原版 10 州边界。",
    },
    worldShape: "square-iso-diamond",
    worldBounds: result.worldBounds,
    stats: result.stats,
    boundary: {
      style: project.boundaryStyle || "natural",
      roughness: project.boundaryRoughness ?? 65,
      affinity: project.boundaryAffinity ?? 70,
      model: "concentric square rings + shared seeded domain-warped radial polylines + geomorph dynamic programming",
      outerShape: "fixed 1250x1250 square; explicit corners; unprojected iso outline is a diamond",
      gateSelection: "lowest local ridge relief for mountain passes / low flow potential for river crossings",
      note: "相邻州共享径向边界，相邻层复用同一内环；最外圈锁定世界四边，内层边界保留自然噪声与地貌贴合。",
    },
    states: result.states.filter((s) => s.enabled).map((s) => ({
      id: s.id,
      layerId: s.layerId,
      layerIndex: s.layerIndex,
      name: s.name,
      kind: s.kind,
      enabled: s.enabled,
      size: s.size,
      anchor: s.anchor,
      innerRadius: s.innerRadius,
      outerRadius: s.outerRadius,
      innerHalfExtent: s.innerHalfExtent,
      outerHalfExtent: s.outerHalfExtent,
      outerCircumradius: s.outerCircumradius,
      ringShape: s.ringShape || "square",
      areaCells: s.areaCells || null,
      sizeOverride: s.sizeOverride === true,
      startAngle: s.startAngle,
      endAngle: s.endAngle,
      boundaryModel: s.boundaryModel || "geometric",
      boundaries: s.boundaries ? {
        outer: s.boundaries.outer,
        inner: s.boundaries.inner,
        start: s.boundaries.start,
        end: s.boundaries.end,
        innerScores: s.boundaries.innerScores,
      } : null,
      polygon: s.polygon,
      bbox: s.bbox,
      barrier: s.barrier,
      landTypes: s.landTypes,
      firstAsset: s.firstAsset,
      secondAssets: s.secondAssets,
      secondDensity: s.secondDensity,
      riverAsset: s.riverAsset,
      mountainAsset: s.mountainAsset,
    })),
    cities: result.cities,
    gates: result.gates,
    resourceNodes: result.resourceNodes,
    roads: result.roads,
    barriers: result.states.filter((s) => s.enabled).flatMap((s) => s.barrierPaths.map((b) => ({ stateId: s.id, ...b }))),
    suggestedRows: {
      world_city: worldCityRows,
      region: regions,
      world_anchor: regions.map((r) => ({
        region_id: r.region_id,
        anchor_wid: r.anchor_wid,
        radius: r.radius,
        halfExtent: r.halfExtent,
        outerCircumradius: r.outerCircumradius,
        ringShape: r.ringShape,
        left_down_wid: r.left_down_wid,
        right_up_wid: r.right_up_wid,
        x: r.x,
        y: r.y,
      })),
      world_junxian: result.cities.filter((c) => c.footprint >= 3).map((c, index) => ({
        junxian_id: index + 101,
        center_wid: c.wid,
        name: c.name,
        region: regionByState.get(c.stateId) || 0,
        x: c.x,
        y: c.y,
        conversionStatus: "suggested-unverified",
      })),
      resource_nodes: result.resourceNodes.map((n) => ({
        wid: n.wid,
        region: regionByState.get(n.stateId) || 0,
        x: n.x,
        y: n.y,
        level: n.level,
        resource: n.resource,
        resourceCode: n.resourceCode,
        resourceChar: n.resourceChar,
        suggestedCityType: 9,
        param: null,
      })),
    },
    terrain: includeTerrain && project.exportTerrainStrings ? result.terrain : null,
    assets: assetManifest,
    conversion: {
      ready: false,
      reason: "尚未写入或验证服务端 world_city/region 表、语言表、land_overrides 与运行期存档；仅生成可转换中间格式。",
      terrainFiles: {
        "terrain_resource.txt": "terrain.resource (ASCII)",
        "terrain_all.bin": "terrain.terrainAll (ASCII bytes)",
        "terrain_deco.bin": "terrain.terrainDeco (ASCII bytes)",
      },
      caution: "替换地形前备份原文件，并重新生成/核对 region、world_anchor、world_city、归属与运行期存档。",
    },
  };
}

export function validateProject(project) {
  const errors = [];
  const warnings = [];
  if (![3, 4].includes(Number(project.layerCount))) errors.push("层数只能为 3 或 4");
  if (!project.states?.some((s) => s.enabled)) errors.push("至少启用一个州");
  for (const state of project.states || []) {
    if (!state.enabled) continue;
    if (!state.name?.trim()) warnings.push(`${state.id} 没有州名`);
    if (!state.landTypes?.length) errors.push(`${state.name || state.id} 至少需要一种土地类型`);
    for (const type of state.landTypes || []) {
      if (!type.levels?.length) errors.push(`${state.name} / ${type.name} 至少需要一个等级`);
    }
  }
  return { errors, warnings };
}
