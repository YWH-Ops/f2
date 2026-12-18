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
  { id: "builtin:base-ground", category: "layer1", name: "Lv1 基础地 · 沙色菱形", colors: ["#b99b63", "#8f7448"], baseTile: true },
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
  { id: "layer1", name: "一级底图 · 基础地面", multiple: false },
  { id: "layer2", name: "二级底图 · 杂色阴影", multiple: true },
  { id: "border", name: "三级图集 · 州界山河", multiple: true },
  { id: "land", name: "四级及以上 · Lv2–9 资源", multiple: true },
  { id: "city", name: "城池", multiple: true },
  { id: "river", name: "河流 · 关卡隔离/州界", multiple: true },
  { id: "road", name: "道路", multiple: true },
  { id: "mountain", name: "山体 · 关卡隔离/州界", multiple: true },
];

export const RESOURCE_PLACEHOLDER_DEFAULTS = {
  1: "builtin:land-wood",
  2: "builtin:land-stone",
  3: "builtin:land-iron",
  4: "builtin:land-food",
};

// 唯一依据：assets/v52/resource-assets.json 与原始 manifest.json。
// 1 级没有对应 world_resource 帧；2 级按产出表使用同等级的混合图，
// 不跨等级借用，也不把混合产出图标成纯资源图。
export const V52_RESOURCE_LEVEL_MAP = {
  2: { 1: "v52:res-22", 2: "v52:res-23", 3: "v52:res-24", 4: "v52:res-25" },
  3: { 1: "v52:res-31", 2: "v52:res-32", 3: "v52:res-33", 4: "v52:res-34" },
  4: { 1: "v52:res-41", 2: "v52:res-42", 3: "v52:res-43", 4: "v52:res-44" },
  5: { 1: "v52:res-51", 2: "v52:res-52", 3: "v52:res-53", 4: "v52:res-54" },
  6: { 1: "v52:res-61", 2: "v52:res-62", 3: "v52:res-63", 4: "v52:res-64" },
  7: { 1: "v52:res-71", 2: "v52:res-72", 3: "v52:res-73", 4: "v52:res-74" },
  8: { 1: "v52:res-81", 2: "v52:res-82", 3: "v52:res-83", 4: "v52:res-84" },
  9: { 1: "v52:res-91", 2: "v52:res-92", 3: "v52:res-93", 4: "v52:res-94" },
};

export const RESOURCE_ASSET_DEFAULTS = RESOURCE_PLACEHOLDER_DEFAULTS;
export const LEGACY_DEMO_ASSET_PREFIX = "upload:demo-";

export function defaultResourceAssetId(resource, level) {
  const res = int(resource, 1, 1, 4);
  const lv = int(level, 1, 1, 9);
  // Lv1 不是资源物件：始终跟随所在州的第一层基础地。
  if (lv === 1) return null;
  return V52_RESOURCE_LEVEL_MAP[lv]?.[res] || RESOURCE_PLACEHOLDER_DEFAULTS[res];
}

export function createResourceBindings() {
  const byLevel = {};
  for (let level = 1; level <= 9; level++) {
    byLevel[level] = {};
    for (const resource of [1, 2, 3, 4]) byLevel[level][resource] = level === 1 ? null : defaultResourceAssetId(resource, level);
  }
  return { version: 2, source: "stardust-v52-manifest", rendering: "base-detail-resource-v1", byLevel };
}

export function migrateResourceBindings(project) {
  const bindings = project.resourceBindings?.byLevel;
  let changed = false;
  if (bindings?.[1]) {
    for (const resource of [1, 2, 3, 4]) {
      if (bindings[1][resource] != null) changed = true;
      bindings[1][resource] = null;
    }
  }
  for (const state of project.states || []) {
    if (!state.firstAsset || state.firstAsset.startsWith("v52:") || state.firstAsset?.startsWith(LEGACY_DEMO_ASSET_PREFIX)) {
      state.firstAsset = "builtin:base-ground";
      changed = true;
    }
    for (const type of state.landTypes || []) {
      for (const levelDef of type.levels || []) {
        if (Number(levelDef.level) !== 1) continue;
        if (levelDef.asset != null || levelDef.assetOverride === true) changed = true;
        levelDef.asset = null;
        levelDef.assetOverride = false;
      }
    }
  }
  if (bindings) {
    for (let level = 1; level <= 9; level++) {
      for (let resource = 1; resource <= 4; resource++) {
        const oldAssetId = bindings[level]?.[resource];
        if (!oldAssetId?.startsWith(LEGACY_DEMO_ASSET_PREFIX)) continue;
        const nextAssetId = defaultResourceAssetId(resource, level);
        bindings[level][resource] = nextAssetId;
        for (const state of project.states || []) {
          for (const type of state.landTypes || []) {
            if (Number(type.resource) !== resource) continue;
            for (const levelDef of type.levels || []) {
              if (Number(levelDef.level) === level && levelDef.asset === oldAssetId) {
                levelDef.asset = nextAssetId;
                if (levelDef.assetOverride === true) levelDef.assetOverride = false;
              }
            }
          }
        }
        changed = true;
      }
    }
    if (changed) {
      project.resourceBindings.version = 2;
      project.resourceBindings.source = "stardust-v52-manifest";
      project.resourceBindings.rendering = "base-detail-resource-v1";
    }
  } else {
    // 更早的工程还没有矩阵：先替换已知的演示 ID，再由 syncStates 把真正的
    // 用户自定义图识别为州级覆盖，避免把演示图误当成用户素材保留。
    for (const state of project.states || []) {
      for (const type of state.landTypes || []) {
        for (const levelDef of type.levels || []) {
          if (!levelDef.asset?.startsWith(LEGACY_DEMO_ASSET_PREFIX)) continue;
          levelDef.asset = defaultResourceAssetId(type.resource, levelDef.level);
          if (levelDef.assetOverride === true) levelDef.assetOverride = false;
          changed = true;
        }
      }
    }
  }
  return changed;
}

export function resourceAssetId(project, resource, level) {
  const res = int(resource, 1, 1, 4);
  const lv = int(level, 1, 1, 9);
  if (lv === 1) return null;
  return project?.resourceBindings?.byLevel?.[lv]?.[res]
    || defaultResourceAssetId(res, lv);
}

/**
 * 将全局“资源 × 等级”绑定写入非州级覆盖的等级槽。
 * 旧工程没有矩阵时，非默认的逐州图片自动识别为 override，避免迁移丢失。
 */
export function applyResourceBindings(project) {
  if (!project.resourceBindings?.byLevel) project.resourceBindings = createResourceBindings();
  for (const state of project.states || []) {
    for (const type of state.landTypes || []) {
      for (const level of type.levels || []) {
        if (Number(level.level) === 1) {
          level.asset = null;
          level.assetOverride = false;
        } else if (level.assetOverride !== true) {
          level.asset = resourceAssetId(project, type.resource, level.level);
        }
      }
    }
  }
  return project;
}

export function setResourceAssetBinding(project, resource, level, assetId) {
  if (!project.resourceBindings?.byLevel) project.resourceBindings = createResourceBindings();
  const res = int(resource, 1, 1, 4);
  const lv = int(level, 1, 1, 9);
  if (lv === 1) return project;
  project.resourceBindings.byLevel[lv][res] = assetId;
  for (const state of project.states || []) {
    for (const type of state.landTypes || []) {
      if (Number(type.resource) !== res) continue;
      for (const levelDef of type.levels || []) {
        if (Number(levelDef.level) === lv && levelDef.assetOverride !== true) levelDef.asset = assetId;
      }
    }
  }
  return project;
}

export const CELL_TRANSFORM_SCHEMA = "stardust.cell-transforms/v1";
export const CELL_TRANSFORM_ACTIONS = ["rotate-cw", "rotate-ccw", "flip-x", "flip-y", "reset"];

export function normalizeCellRect(rect, worldSize = 1250) {
  if (!rect) return null;
  const x0 = clamp(Math.floor(Number(rect.x0 ?? rect.minX)), 0, worldSize - 1);
  const y0 = clamp(Math.floor(Number(rect.y0 ?? rect.minY)), 0, worldSize - 1);
  const x1 = clamp(Math.floor(Number(rect.x1 ?? rect.maxX)), 0, worldSize - 1);
  const y1 = clamp(Math.floor(Number(rect.y1 ?? rect.maxY)), 0, worldSize - 1);
  if (![x0, y0, x1, y1].every(Number.isFinite)) return null;
  return { x0: Math.min(x0, x1), y0: Math.min(y0, y1), x1: Math.max(x0, x1), y1: Math.max(y0, y1) };
}

export function createCellTransform(project, action, rect, options = {}) {
  if (!CELL_TRANSFORM_ACTIONS.includes(action)) throw new Error(`不支持的地块方向操作：${action}`);
  const bounds = normalizeCellRect(rect, options.worldSize || project.worldSize || 1250);
  if (!bounds) throw new Error("地块范围无效");
  const entry = {
    id: options.id || `ct-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`,
    action,
    ...bounds,
    layers: Array.isArray(options.layers) && options.layers.length ? [...new Set(options.layers)] : ["base", "detail", "resource"],
    stateIds: Array.isArray(options.stateIds) && options.stateIds.length ? [...new Set(options.stateIds)] : undefined,
    createdAt: options.createdAt || new Date().toISOString(),
  };
  if (!entry.stateIds?.length) delete entry.stateIds;
  return entry;
}

export function appendCellTransform(project, entry) {
  if (!project.cellTransforms || typeof project.cellTransforms !== "object" || Array.isArray(project.cellTransforms)) {
    project.cellTransforms = { schema: CELL_TRANSFORM_SCHEMA, operations: [] };
  }
  if (!Array.isArray(project.cellTransforms.operations)) project.cellTransforms.operations = [];
  project.cellTransforms.schema = CELL_TRANSFORM_SCHEMA;
  project.cellTransforms.operations.push(entry);
  return entry;
}

/**
 * 返回单格的累计仿射变换。矩阵作用于以格中心为原点的归一化正方形坐标：
 * x 向右、y 向下；旋转为屏幕顺时针。操作按记录顺序合成。
 */
export function cellTransformAt(project, x, y, stateId = null, layer = null) {
  const operations = project?.cellTransforms?.operations || project?.operations || [];
  let a = 1, b = 0, c = 0, d = 1;
  let found = false;
  for (const op of operations) {
    if (!op || x < op.x0 || x > op.x1 || y < op.y0 || y > op.y1) continue;
    if (layer && op.layers?.length && !op.layers.includes(layer)) continue;
    if (op.stateIds?.length && (!stateId || !op.stateIds.includes(stateId))) continue;
    if (op.action === "reset") {
      a = 1; b = 0; c = 0; d = 1;
      found = true;
      continue;
    }
    let na = a, nb = b, nc = c, nd = d;
    if (op.action === "rotate-cw") {
      // 新点 = 旧矩阵 × 顺时针 90°：(x,y) -> (-y,x)。
      na = c; nb = d; nc = -a; nd = -b;
    } else if (op.action === "rotate-ccw") {
      na = -c; nb = -d; nc = a; nd = b;
    } else if (op.action === "flip-x") {
      na = -a; nb = -b;
    } else if (op.action === "flip-y") {
      nc = -c; nd = -d;
    } else continue;
    a = na; b = nb; c = nc; d = nd;
    found = true;
  }
  const clean = (n) => Object.is(n, -0) ? 0 : n;
  a = clean(a); b = clean(b); c = clean(c); d = clean(d);
  return found ? { a, b, c, d, identity: a === 1 && b === 0 && c === 0 && d === 1 } : null;
}

export function cellTransformStats(project) {
  const operations = project?.cellTransforms?.operations || [];
  return {
    operations: operations.length,
    active: operations.filter((op) => op.action !== "reset").length,
    bounds: operations.length ? normalizeCellRect({
      x0: Math.min(...operations.map((op) => op.x0)),
      y0: Math.min(...operations.map((op) => op.y0)),
      x1: Math.max(...operations.map((op) => op.x1)),
      y1: Math.max(...operations.map((op) => op.y1)),
    }) : null,
  };
}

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
    firstAsset: "builtin:base-ground",
    secondAssets: ["builtin:detail-crack", "builtin:detail-rock"],
    secondDensity: 35,
    borderEnabled: true,
    borderAssets: ["builtin:mountain-gray", "builtin:mountain-brown"],
    borderKind: "auto",
    borderDensity: 38,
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
    resourceBindings: createResourceBindings(),
    boundaryStyle: "natural",
    boundaryRoughness: 65,
    innerIrregularity: 72,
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
    showDiamondBorders: true,
    showCellGrid: true,
    cellTransforms: { schema: CELL_TRANSFORM_SCHEMA, operations: [] },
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
  project.showDiamondBorders = project.showDiamondBorders !== false;
  project.showCellGrid = project.showCellGrid !== false;
  if (!project.cellTransforms || typeof project.cellTransforms !== "object" || Array.isArray(project.cellTransforms)) {
    project.cellTransforms = { schema: CELL_TRANSFORM_SCHEMA, operations: [] };
  }
  if (!Array.isArray(project.cellTransforms.operations)) project.cellTransforms.operations = [];
  project.cellTransforms.schema = CELL_TRANSFORM_SCHEMA;
  if (!project.resourceBindings?.byLevel) {
    project.resourceBindings = createResourceBindings();
    for (const state of project.states || []) {
      for (const type of state.landTypes || []) {
        for (const level of type.levels || []) {
          const defaultAssetId = defaultResourceAssetId(type.resource, level.level);
          const isKnownDefault = level.asset === RESOURCE_PLACEHOLDER_DEFAULTS[type.resource] || (defaultAssetId && level.asset === defaultAssetId);
          if (Number(level.level) > 1 && level.asset && !isKnownDefault && !level.asset.startsWith(LEGACY_DEMO_ASSET_PREFIX)) level.assetOverride = true;
        }
      }
    }
  }
  for (const state of project.states || []) {
    if (!Array.isArray(state.borderAssets)) state.borderAssets = ["builtin:mountain-gray", "builtin:mountain-brown"];
    state.borderEnabled = state.borderEnabled !== false && state.borderAssets.length > 0;
    state.borderKind = ["auto", "mountain", "river"].includes(state.borderKind) ? state.borderKind : "auto";
    state.borderDensity = int(state.borderDensity, 38, 0, 100);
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
  if (!project.resourceBindings?.byLevel) project.resourceBindings = createResourceBindings();
  project.resourceBindings.byLevel[1] = { 1: null, 2: null, 3: null, 4: null };
  for (const state of project.states) {
    // 旧版本曾把 2–9 级资源图误用于一级地面；只迁移这些已知资源/演示绑定，
    // 用户在 2–9 级上传的图和真正的州级覆盖不动。
    if (!state.firstAsset || state.firstAsset.startsWith("v52:") || state.firstAsset?.startsWith(LEGACY_DEMO_ASSET_PREFIX)) {
      state.firstAsset = "builtin:base-ground";
    }
    for (const type of state.landTypes || []) {
      for (const level of type.levels || []) {
        if (Number(level.level) === 1) {
          level.asset = null;
          level.assetOverride = false;
        } else if (level.assetOverride !== true) {
          level.asset = resourceAssetId(project, type.resource, level.level);
        }
      }
    }
  }
  project.innerIrregularity = int(project.innerIrregularity ?? 72, 72, 0, 100);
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
    target.secondAssets = [...(source.secondAssets || [])];
    target.secondDensity = source.secondDensity;
    target.borderEnabled = source.borderEnabled !== false;
    target.borderAssets = [...(source.borderAssets || [])];
    target.borderKind = source.borderKind || "auto";
    target.borderDensity = source.borderDensity ?? 38;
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
 * 层带目标面积分配。inner/outer 是面积等效尺度：
 * 最外层 outer=625（固定菱形半边长）；内层由 OrganicBoundarySet
 * 按围合面积校准，不再使用同心方形环。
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
      shape: i === 0 ? "diamond" : "organic",
      targetArea: WORLD_SIZE * WORLD_SIZE * weights[i] / total,
      cumulativeArea: WORLD_SIZE * WORLD_SIZE * remaining / total,
    };
    outer = inner;
    return band;
  });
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

function computeLayerAngles(configs, boundarySet) {
  const weights = configs.map(stateSizeWeight);
  const total = weights.reduce((a, b) => a + b, 0) || 1;
  let cursor = 0;
  const fractions = [0];
  for (const weight of weights) {
    cursor += weight / total;
    fractions.push(cursor);
  }
  fractions[fractions.length - 1] = 1;
  return boundarySet.anglesForAreaFractions(fractions);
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

const BOUNDARY_START = -Math.PI / 2;
const BOUNDARY_END = Math.PI * 1.5;
const BOUNDARY_SAMPLES = 960;

function normalizeBoundaryAngle(theta) {
  let a = theta;
  while (a < BOUNDARY_START) a += TAU;
  while (a > BOUNDARY_END) a -= TAU;
  return clamp(a, BOUNDARY_START, BOUNDARY_END);
}

function signedPathArea(cx, cy, points) {
  let twice = 0;
  for (let i = 0; i < points.length; i++) {
    const a = points[i];
    const b = points[(i + 1) % points.length];
    twice += (a.x - cx) * (b.y - cy) - (a.y - cy) * (b.x - cx);
  }
  return twice / 2;
}

/**
 * 一条以世界中心为星型原点的闭合边界。angles 是绕中心的展开角，
 * cumulative 是从 BOUNDARY_START 到该顶点的扇形有向面积。
 */
function makeBoundaryShape(cx, cy, scale, radialFunction, options = {}) {
  const angles = [];
  if (options.fixedDiamond) {
    for (let i = 0; i <= BOUNDARY_SAMPLES; i++) {
      angles.push(BOUNDARY_START + (TAU * i) / BOUNDARY_SAMPLES);
    }
    for (const corner of SQUARE_CORNER_ANGLES) {
      let a = corner;
      while (a < BOUNDARY_START) a += TAU;
      if (a > BOUNDARY_START && a < BOUNDARY_END) angles.push(a);
    }
    angles.sort((a, b) => a - b);
  } else {
    for (let i = 0; i <= BOUNDARY_SAMPLES; i++) angles.push(BOUNDARY_START + (TAU * i) / BOUNDARY_SAMPLES);
  }
  const dedupedAngles = angles.filter((a, i) => i === 0 || Math.abs(a - angles[i - 1]) > 1e-8);
  const points = dedupedAngles.map((theta) => {
    const r = Math.max(1, radialFunction(theta));
    return { x: cx + Math.cos(theta) * r, y: cy + Math.sin(theta) * r };
  });
  const cumulative = [0];
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1];
    const b = points[i];
    const cross = (a.x - cx) * (b.y - cy) - (a.y - cy) * (b.x - cx);
    cumulative.push(cumulative[i - 1] + cross / 2);
  }
  const area = Math.abs(signedPathArea(cx, cy, points));

  function segmentAt(theta) {
    const a = normalizeBoundaryAngle(theta);
    if (a <= dedupedAngles[0]) return { index: 0, t: 0, angle: dedupedAngles[0] };
    const last = dedupedAngles.length - 1;
    if (a >= dedupedAngles[last]) return { index: last - 1, t: 1, angle: BOUNDARY_END };
    let low = 0;
    let high = last;
    while (high - low > 1) {
      const mid = (low + high) >> 1;
      if (dedupedAngles[mid] <= a) low = mid;
      else high = mid;
    }
    const span = dedupedAngles[low + 1] - dedupedAngles[low];
    return { index: low, t: span > 1e-10 ? (a - dedupedAngles[low]) / span : 0, angle: a };
  }

  function pointAt(theta) {
    const { index, t } = segmentAt(theta);
    const a = points[index];
    const b = points[index + 1];
    return { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
  }

  function radiusAt(theta) {
    const p = pointAt(theta);
    return Math.hypot(p.x - cx, p.y - cy);
  }

  function areaAt(theta) {
    const { index, t } = segmentAt(theta);
    const a = points[index];
    const b = points[index + 1];
    const p = { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
    const cross = (a.x - cx) * (p.y - cy) - (a.y - cy) * (p.x - cx);
    return cumulative[index] + cross / 2;
  }

  function sampleSector(start, end, minimumSteps = 24) {
    const from = normalizeBoundaryAngle(start);
    const to = Math.max(from + 1e-8, normalizeBoundaryAngle(end) + (end > BOUNDARY_END ? TAU : 0));
    const count = Math.max(minimumSteps, Math.ceil((to - from) * 150));
    const sampleAngles = Array.from({ length: count + 1 }, (_, i) => from + ((to - from) * i) / count);
    for (const a of dedupedAngles) if (a > from + 1e-8 && a < to - 1e-8) sampleAngles.push(a);
    sampleAngles.sort((a, b) => a - b);
    const filtered = sampleAngles.filter((a, i) => i === 0 || Math.abs(a - sampleAngles[i - 1]) > 1e-7);
    return { angles: filtered, points: filtered.map(pointAt) };
  }

  let maxRadius = 0;
  for (const p of points) maxRadius = Math.max(maxRadius, Math.hypot(p.x - cx, p.y - cy));
  return {
    cx, cy, scale, points, angles: dedupedAngles, cumulative, area, maxRadius,
    fixedDiamond: options.fixedDiamond === true,
    radialFunction, pointAt, radiusAt, areaAt, sampleSector,
  };
}

/**
 * 创建固定菱形外边界 + 每层独立有机内边界。
 * 每条有机边界先确定归一化形状，再按目标围合面积反解 scale；
 * 因而不规则轮廓不会破坏层面积权重。
 */
function createBoundarySet(project, cx, cy, seed, bands) {
  const irregularity = clamp(Number(project.innerIrregularity ?? 72), 0, 100) / 100;
  const shapes = [];
  const squareUnit = (theta) => 1 / Math.max(Math.abs(Math.cos(theta)), Math.abs(Math.sin(theta)), 1e-9);
  const outer = makeBoundaryShape(cx, cy, WORLD_SIZE / 2, (theta) => (WORLD_SIZE / 2) * squareUnit(theta), { fixedDiamond: true });
  shapes.push(outer);

  for (let layerIndex = 1; layerIndex < bands.length; layerIndex++) {
    const desiredArea = Math.max(1, bands[layerIndex - 1].cumulativeArea);
    const phase = hash2(layerIndex * 17 + 3, 11, seed) * TAU;
    const frequency = 1.15 + hash2(layerIndex, 29, seed) * 0.65;
    const ownUnit = (theta) => {
      const broad = circularNoise(theta + phase, seed + layerIndex * 1733, frequency, 3) - 0.5;
      const asymmetric = Math.sin(theta + phase * 0.7) * 0.55;
      const lobe = Math.sin(theta * 2 + phase) * 0.42 + Math.sin(theta * 3 - phase * 0.63) * 0.27;
      const detail = Math.sin(theta * 5 + phase * 1.7) * 0.10;
      const amplitude = 0.018 + irregularity * 0.205;
      return Math.max(0.68, 1 + amplitude * (broad * 1.45 + asymmetric * 0.55 + lobe + detail));
    };
    let shape = null;
    const blends = [0, 0.22, 0.45, 0.68, 0.84, 1];
    for (let attempt = 0; attempt < blends.length; attempt++) {
      const blend = blends[attempt];
      const parent = shapes[layerIndex - 1];
      const candidateUnit = (theta) => {
        const own = ownUnit(theta);
        if (!blend) return own;
        const parentUnit = parent.radialFunction(theta) / parent.scale;
        return own * (1 - blend) + parentUnit * blend;
      };
      const unitArea = Math.abs(signedPathArea(cx, cy, makeBoundaryShape(cx, cy, 1, candidateUnit).points));
      const scale = Math.sqrt(desiredArea / Math.max(1e-6, unitArea));
      const candidate = makeBoundaryShape(cx, cy, scale, (theta) => scale * candidateUnit(theta));
      let nested = true;
      const checkCount = 360;
      for (let i = 0; i < checkCount; i++) {
        const theta = BOUNDARY_START + (TAU * i) / checkCount;
        const margin = blend >= 1 ? 1e-7 : 0.8;
        if (candidate.radiusAt(theta) >= parent.radiusAt(theta) - margin) {
          nested = false;
          break;
        }
      }
      shape = candidate;
      if (nested) break;
    }
    shapes.push(shape);
  }

  function layer(layerIndex) {
    const outerShape = shapes[layerIndex];
    const innerShape = shapes[layerIndex + 1] || null;
    return {
      outer: outerShape,
      inner: innerShape,
      anglesForAreaFractions(fractions) {
        const total = outerShape.area - (innerShape?.area || 0);
        const areaAt = (theta) => outerShape.areaAt(theta) - (innerShape?.areaAt(theta) || 0);
        return fractions.map((fraction, index) => {
          if (index === 0) return BOUNDARY_START;
          if (index === fractions.length - 1) return BOUNDARY_END;
          const target = total * clamp(fraction, 0, 1);
          let low = BOUNDARY_START;
          let high = BOUNDARY_END;
          for (let i = 0; i < 34; i++) {
            const mid = (low + high) / 2;
            if (areaAt(mid) < target) low = mid;
            else high = mid;
          }
          return (low + high) / 2;
        });
      },
    };
  }

  return { shapes, layer, irregularity };
}

function buildNaturalLayout(project, layer, layerIndex, cx, cy, worldHalf, seed, band, sharedOuter, boundaryGeometry) {
  const innerShape = boundaryGeometry.inner;
  const outerShape = boundaryGeometry.outer;
  const innerBase = innerShape?.scale || 0;
  const outerBase = outerShape.scale;
  const outerFixed = layerIndex === 0;
  const configs = project.states
    .filter((s) => s.layerId === layer.id)
    .sort((a, b) => Number(a.id.split("-S")[1]) - Number(b.id.split("-S")[1]));
  const angles = computeLayerAngles(configs, boundaryGeometry);
  const count = configs.length;
  const pitch = TAU / Math.max(1, count);
  const roughness = clamp(Number(project.boundaryRoughness ?? 65), 0, 100) / 100;
  const simpleSides = project.boundaryStyle === "geometric";
  const sideSteps = simpleSides ? 2 : 20;
  const innerSectors = [];

  function ringRadius(which, theta) {
    if (which === "inner") return innerShape?.radiusAt(theta) || 0;
    return outerShape.radiusAt(theta);
  }

  function ringPoint(which, theta) {
    if (which === "inner" && !innerShape) return { x: cx, y: cy };
    return which === "inner" ? innerShape.pointAt(theta) : outerShape.pointAt(theta);
  }

  function sharedOuterSector(theta) {
    if (!sharedOuter?.innerSectors?.length) return null;
    let sector = sharedOuter.innerSectors.find((s) => theta >= s.startAngle - 1e-8 && theta <= s.endAngle + 1e-8);
    if (!sector) sector = sharedOuter.innerSectors[sharedOuter.innerSectors.length - 1];
    return sector;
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
    const base = {
      x: inner.x + (outer.x - inner.x) * t,
      y: inner.y + (outer.y - inner.y) * t,
    };
    if (simpleSides) return base;
    const dx = outer.x - inner.x;
    const dy = outer.y - inner.y;
    const length = Math.hypot(dx, dy) || 1;
    const nx = -dy / length;
    const ny = dx / length;
    const envelope = Math.sin(Math.PI * t);
    const domain = valueNoise(Math.cos(theta) * 2.7 + t * 1.4, Math.sin(theta) * 2.7 - t * 0.9, seed + layerIndex * 173 + 17);
    const meander = circularNoise(theta + t * 0.72, seed + 401, 1.7, 3);
    const fine = circularNoise(theta - t * 0.38, seed + 887, 4.2, 2);
    const maxOffset = Math.min(54, length * 0.22) * roughness;
    const offset = envelope * maxOffset * (
      (domain - 0.5) * 1.55
      + (meander - 0.5) * 1.15
      + (fine - 0.5) * 0.32
    );
    return { x: base.x + nx * offset, y: base.y + ny * offset };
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
    sides[i] = !simpleSides && affinityAmount > 0 && roughness > 0
      ? snapSideToLandform(base, seed + layerIndex * 173 + (i % count) * 31, affinityAmount, preferredKind, roughness)
      : base;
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
    innerShape,
    outerShape,
    outerFixed,
    sharedOuter,
    roughness,
    simpleSides,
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
    const sampled = layout.innerShape
      ? layout.innerShape.sampleSector(startAngle, endAngle, Math.max(20, Math.ceil(Math.abs(endAngle - startAngle) * 46)))
      : { angles: [startAngle, endAngle], points: [{ x: layout.cx, y: layout.cy }, { x: layout.cx, y: layout.cy }] };
    const angles = sampled.angles;
    const base = sampled.points;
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
      const affinity = base.map((p, i) => {
        const before = base[Math.max(0, i - 1)];
        const after = base[Math.min(base.length - 1, i + 1)];
        const tx = after.x - before.x;
        const ty = after.y - before.y;
        const len = Math.hypot(tx, ty) || 1;
        const nx = -ty / len;
        const ny = tx / len;
        return offsets.map((offset) => geomorphPotential(p.x + nx * offset, p.y + ny * offset, seed + layerIndex * 37, kind));
      });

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
        const before = base[i - 1];
        const after = base[i + 1];
        const tx = after.x - before.x;
        const ty = after.y - before.y;
        const len = Math.hypot(tx, ty) || 1;
        const offset = offsets[chosen[i]];
        return { x: p.x + (-ty / len) * offset, y: p.y + (tx / len) * offset };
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
    const sampled = layout.outerShape.sampleSector(startAngle, endAngle, Math.max(22, Math.ceil((endAngle - startAngle) * 48)));
    outer = sampled.points;
    outerAngles = sampled.angles;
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
      const edge = layout.outerShape.pointAt(angle);
      return { x: cx + (edge.x - cx) * (0.25 + t * 0.65), y: cy + (edge.y - cy) * (0.25 + t * 0.65) };
    }
    // 先按展开角取内外边界，再在两点之间插值；支持不规则凹向与层中心漂移。
    const innerPoint = pathPointAtAngle(inner, innerAngles, angle);
    const outerPoint = pathPointAtAngle(outer, outerAngles, angle);
    if (innerPoint && outerPoint) {
      return {
        x: innerPoint.x + (outerPoint.x - innerPoint.x) * t,
        y: innerPoint.y + (outerPoint.y - innerPoint.y) * t,
      };
    }
    return { x: cx, y: cy };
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
    outerCircumradius: layout.outerShape.maxRadius,
    innerCircumradius: layout.innerShape?.maxRadius || 0,
    innerArea: layout.innerShape?.area || 0,
    outerArea: layout.outerShape.area,
    ringShape: layerIndex === 0 ? "diamond-outer/organic-inner" : "organic",
    outerShape: layerIndex === 0 ? "diamond" : "organic",
    innerShape: fullDisk ? "none" : "organic",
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
  return makeNaturalGeometry(project, layer, layerIndex, state, index, cx, cy, worldRadius, layout);
}

export function stateContains(state, x, y, cx, cy) {
  return state.scanlines ? insideScanlines(state, x, y) : pointInPolygon(x, y, state.polygon);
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

function borderPointKey(p) {
  return `${p.x},${p.y}`;
}

/**
 * 将散乱的单位格边拼成连续折线。每条输入边恰好进入一条链；
 * 三路/四路州界节点允许拆成多条链，渲染时圆头端点仍会无缝相接。
 */
export function buildBorderChains(segments = []) {
  const incident = new Map();
  segments.forEach((segment, index) => {
    for (const point of segment.points.slice(0, 2)) {
      const key = borderPointKey(point);
      if (!incident.has(key)) incident.set(key, []);
      incident.get(key).push(index);
    }
  });
  const used = new Uint8Array(segments.length);
  const chains = [];

  function otherPoint(segment, point) {
    const [a, b] = segment.points;
    return borderPointKey(a) === borderPointKey(point) ? b : a;
  }

  function nextUnused(point, direction) {
    const candidates = incident.get(borderPointKey(point)) || [];
    let best = -1;
    let bestScore = -Infinity;
    for (const index of candidates) {
      if (used[index]) continue;
      const segment = segments[index];
      const next = otherPoint(segment, point);
      const dx = next.x - point.x;
      const dy = next.y - point.y;
      // 单位格边只需比较方向点积；优先直行，避免在节点处突然折返。
      const score = dx * direction.x + dy * direction.y + hash2(point.x, point.y, index + 31) * 0.001;
      if (score > bestScore) {
        bestScore = score;
        best = index;
      }
    }
    return best;
  }

  for (let index = 0; index < segments.length; index++) {
    if (used[index]) continue;
    const first = segments[index];
    used[index] = 1;
    const points = [first.points[0], first.points[1]];

    let end = points[points.length - 1];
    let endDirection = { x: end.x - points[points.length - 2].x, y: end.y - points[points.length - 2].y };
    for (let guard = 0; guard <= segments.length; guard++) {
      const nextIndex = nextUnused(end, endDirection);
      if (nextIndex < 0) break;
      used[nextIndex] = 1;
      const next = otherPoint(segments[nextIndex], end);
      endDirection = { x: next.x - end.x, y: next.y - end.y };
      points.push(next);
      end = next;
    }

    let start = points[0];
    let startDirection = { x: start.x - points[1].x, y: start.y - points[1].y };
    for (let guard = 0; guard <= segments.length; guard++) {
      const nextIndex = nextUnused(start, startDirection);
      if (nextIndex < 0) break;
      used[nextIndex] = 1;
      const next = otherPoint(segments[nextIndex], start);
      startDirection = { x: next.x - start.x, y: next.y - start.y };
      points.unshift(next);
      start = next;
    }

    chains.push({
      points,
      length: points.length - 1,
      neighborStateId: first.neighborStateId,
    });
  }
  return chains;
}

export function borderPairKey(stateA, stateB) {
  return [stateA, stateB].sort().join("::");
}

/** 内置素材可直接按 ID 识别；自定义素材由调用方传入 assets 补充分类。 */
export function classifyBorderAsset(assetId, assets = []) {
  const asset = assets.find((a) => a.id === assetId);
  const category = String(asset?.category || "");
  if (category === "river" || category === "water" || String(assetId).startsWith("builtin:river")) return "river";
  if (category === "mountain" || String(assetId).startsWith("builtin:mountain")) return "mountain";
  // 与旧预览一致：三级非河流素材按山体处理，未知上传图也不会被当成河。
  return "mountain";
}

export function selectBorderKind(state, kindOf = classifyBorderAsset) {
  if (!state || state.enabled === false || state.borderEnabled === false || !state.borderAssets?.length) return null;
  const kinds = [...new Set(state.borderAssets.map((id) => kindOf(id)).filter((kind) => kind === "river" || kind === "mountain"))];
  if (!kinds.length) return null;
  // 显式类型优先于关卡隔离方式；旧工程的 auto 仍保持原来的“跟随隔离方式”。
  if (["river", "mountain"].includes(state.borderKind)) return kinds.includes(state.borderKind) ? state.borderKind : null;
  if (["river", "mountain"].includes(state.barrier) && kinds.includes(state.barrier)) return state.barrier;
  return kinds[0];
}

/**
 * 每个州对只选一个绘制方和一种地貌。当前编辑州 > 多选州 > 州 ID 字典序；
 * 未开启/未配置三级边界的一方不参与候选，因此关闭后另一方仍可显示。
 */
export function resolveBorderPairs(states, options = {}) {
  const kindOf = options.kindOf || classifyBorderAsset;
  const currentStateId = options.currentStateId || null;
  const selectedStateIds = options.selectedStateIds instanceof Set
    ? options.selectedStateIds
    : new Set(options.selectedStateIds || []);
  const byId = new Map(states.map((s) => [s.id, s]));
  const pairs = new Map();

  const addPair = (a, b) => {
    if (!a || !b || a === b) return;
    const key = borderPairKey(a, b);
    if (pairs.has(key)) return;
    const candidates = [a, b]
      .map((id) => byId.get(id))
      .filter((state) => selectBorderKind(state, kindOf));
    if (!candidates.length) return;
    const rank = (state) => state.id === currentStateId ? 0 : selectedStateIds.has(state.id) ? 1 : 2;
    candidates.sort((aState, bState) => rank(aState) - rank(bState) || aState.id.localeCompare(bState.id));
    const winner = candidates[0];
    const kind = selectBorderKind(winner, kindOf);
    const assetIds = winner.borderAssets.filter((id) => kindOf(id) === kind);
    pairs.set(key, {
      key,
      stateA: a < b ? a : b,
      stateB: a < b ? b : a,
      winnerStateId: winner.id,
      neighborStateId: winner.id === a ? b : a,
      kind,
      assetIds,
      density: winner.borderDensity ?? 38,
    });
  };

  for (const state of states) {
    for (const segment of [...(state.borderSegments || []), ...(state.borderDecor || [])]) {
      addPair(state.id, segment.neighborStateId);
    }
  }
  return pairs;
}

function squaredPointSegmentDistance(p, a, b) {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const lengthSq = dx * dx + dy * dy || 1;
  const t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / lengthSq));
  return (p.x - a.x - t * dx) ** 2 + (p.y - a.y - t * dy) ** 2;
}

function runsForFlags(flags, expected) {
  const runs = [];
  let start = -1;
  for (let i = 0; i <= flags.length; i++) {
    const matches = i < flags.length && flags[i] === expected;
    if (matches && start < 0) start = i;
    if (!matches && start >= 0) {
      runs.push([start, i - 1]);
      start = -1;
    }
  }
  return runs;
}

/**
 * 关卡路径与栅格化共享边界的坐标来源不同（折线取整 vs 单位格边），
 * 3 个世界单位内均视为重合。只记录覆盖关系，不删除 barrierPaths，也不改地形码。
 */
export function attachBarrierBorderCoverage(states, tolerance = 3) {
  const toleranceSq = tolerance * tolerance;
  for (const state of states) {
    const groups = new Map();
    for (const segment of state.borderSegments || []) {
      if (!groups.has(segment.neighborStateId)) groups.set(segment.neighborStateId, []);
      groups.get(segment.neighborStateId).push(segment);
    }
    for (const barrier of state.barrierPaths || []) {
      const points = barrier.points || [];
      const sharedBorders = [];
      for (const [neighborStateId, segments] of groups) {
        const coveredFlags = points.map((p) => {
          let minDistanceSq = Infinity;
          for (const segment of segments) {
            if (segment.points?.length < 2) continue;
            minDistanceSq = Math.min(minDistanceSq, squaredPointSegmentDistance(p, segment.points[0], segment.points[1]));
            if (minDistanceSq <= toleranceSq) break;
          }
          return minDistanceSq <= toleranceSq;
        });
        const coveredCount = coveredFlags.filter(Boolean).length;
        if (!coveredCount) continue;
        sharedBorders.push({
          neighborStateId,
          coverage: Number((points.length ? coveredCount / points.length : 0).toFixed(4)),
          tolerance,
          coveredRuns: runsForFlags(coveredFlags, true),
        });
      }
      sharedBorders.sort((a, b) => b.coverage - a.coverage || a.neighborStateId.localeCompare(b.neighborStateId));
      if (sharedBorders.length) {
        barrier.sharedBorders = sharedBorders;
        // 兼容只读取单一邻州的旧消费者；完整并集以 sharedBorders 为准。
        barrier.sharedBorder = {
          ...sharedBorders[0],
          uncoveredRuns: [],
        };
      } else {
        delete barrier.sharedBorders;
        delete barrier.sharedBorder;
      }
    }
  }
  return states;
}

export function barrierDrawRuns(barrier, visibleBorderPairs = true) {
  const count = barrier.points?.length || 0;
  if (!count) return [];
  const records = barrier.sharedBorders || (barrier.sharedBorder ? [barrier.sharedBorder] : []);
  const covered = new Uint8Array(count);
  let hasVisibleCoverage = false;
  for (const record of records) {
    const pairVisible = typeof visibleBorderPairs === "function"
      ? visibleBorderPairs(record.neighborStateId)
      : visibleBorderPairs;
    if (!pairVisible) continue;
    hasVisibleCoverage = true;
    if (record.coveredRuns) {
      for (const [from, to] of record.coveredRuns) {
        for (let i = Math.max(0, from); i <= Math.min(count - 1, to); i++) covered[i] = 1;
      }
    } else if (record.uncoveredRuns) {
      // 兼容旧数据：uncoveredRuns 之外的点视为已覆盖。
      const uncovered = new Uint8Array(count);
      for (const [from, to] of record.uncoveredRuns) {
        for (let i = Math.max(0, from); i <= Math.min(count - 1, to); i++) uncovered[i] = 1;
      }
      for (let i = 0; i < count; i++) if (!uncovered[i]) covered[i] = 1;
    }
  }
  if (!hasVisibleCoverage && records.length) {
    // 所有关联州对都关闭三级边界：完整恢复隔离带。
    return [[0, count - 1]];
  }
  const flags = Array.from(covered, (value) => !value);
  return runsForFlags(flags, true);
}

/** 展开实际要画的边界链：每个州对只来自 winner，且每条链只使用一种素材。 */
export function planBorderDecor(states, options = {}) {
  const kindOf = options.kindOf || classifyBorderAsset;
  const pairs = options.pairs || resolveBorderPairs(states, { ...options, kindOf });
  const byId = new Map(states.map((s) => [s.id, s]));
  const plan = [];
  for (const pair of pairs.values()) {
    const state = byId.get(pair.winnerStateId);
    if (!state) continue;
    for (const item of state.borderDecor || []) {
      if (item.neighborStateId !== pair.neighborStateId || !item.points?.length) continue;
      const preferred = pair.assetIds.includes(item.asset) ? item.asset : pair.assetIds[0];
      plan.push({ state, item, pair, kind: pair.kind, assetId: preferred, density: pair.density });
    }
  }
  return plan;
}

export function layoutStateBorderDecor(state, seed = 20261217) {
  state.borderDecor = [];
  if (state.enabled === false || state.borderEnabled === false || !state.borderAssets?.length) return state.borderDecor;

  const groups = new Map();
  for (const segment of state.borderSegments || []) {
    const neighbor = segment.neighborStateId;
    if (!groups.has(neighbor)) groups.set(neighbor, []);
    groups.get(neighbor).push(segment);
  }

  let serial = 0;
  for (const [neighbor, segments] of groups) {
    const chains = buildBorderChains(segments);
    for (const chain of chains) {
      const middle = chain.points[Math.floor(chain.points.length / 2)] || chain.points[0];
      const before = chain.points[Math.max(0, Math.floor(chain.points.length / 2) - 1)];
      const asset = state.borderAssets[Math.floor(hash2(middle.x, middle.y, seed + 811 + serial) * state.borderAssets.length)];
      state.borderDecor.push({
        x: middle.x,
        y: middle.y,
        angle: Math.atan2(middle.y - before.y, middle.x - before.x),
        asset,
        scale: 0.9 + hash2(middle.x, middle.y, seed + 919 + serial) * 0.2,
        neighborStateId: neighbor,
        points: chain.points,
        length: chain.length,
        continuous: true,
      });
      serial++;
    }
  }
  return state.borderDecor;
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
  const boundarySet = createBoundarySet(project, cx, cy, seed, project.layers.map((layer) => radialBands.get(layer.id)));
  const layerAngles = new Map();
  project.layers.forEach((layer, layerIndex) => {
    const configs = project.states.filter((s) => s.layerId === layer.id).sort((a, b) => Number(a.id.split("-S")[1]) - Number(b.id.split("-S")[1]));
    layerAngles.set(layer.id, computeLayerAngles(configs, boundarySet.layer(layerIndex)));
  });
  const naturalLayouts = new Map();
  let previousLayout = null;
  project.layers.forEach((layer, layerIndex) => {
    const configs = project.states
      .filter((s) => s.layerId === layer.id)
      .sort((a, b) => Number(a.id.split("-S")[1]) - Number(b.id.split("-S")[1]));
    const layout = buildNaturalLayout(
      project, layer, layerIndex, cx, cy, worldHalf,
      seed + layerIndex * 7919, radialBands.get(layer.id), previousLayout, boundarySet.layer(layerIndex),
    );
    optimizeInnerBoundaries(project, layout, configs, layerIndex, layout.seed);
    naturalLayouts.set(layer.id, layout);
    previousLayout = layout;
  });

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
      state.boundaryModel = project.boundaryStyle === "geometric" ? "geometric" : "natural";
      state.scanlines = buildScanlines(state.polygon, state.bbox);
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

  // 三级图集：只提取州与州之间的分界边，世界外轮廓不生成山河装饰。
  // 这是独立的预览/导出数据，不修改 geometry.polygon、关卡缺口或道路生成。
  const borderGroups = new Map(states.filter((s) => s.enabled).map((s) => [s.id, []]));
  for (let y = 0; y < worldSize; y++) {
    for (let x = 0; x < worldSize; x++) {
      const a = stateByCell[y * worldSize + x];
      if (a < 0) continue;
      const candidates = [
        [x + 1, y, [[x + 1, y], [x + 1, y + 1]]],
        [x, y + 1, [[x, y + 1], [x + 1, y + 1]]],
      ];
      for (const [nx, ny, segment] of candidates) {
        if (nx >= worldSize || ny >= worldSize) continue;
        const b = stateByCell[ny * worldSize + nx];
        if (b < 0 || a === b) continue;
        const source = states[a];
        const target = states[b];
        const points = segment.map(([px, py]) => ({ x: px, y: py }));
        borderGroups.get(source.id)?.push({ points, neighborStateId: target.id });
        borderGroups.get(target.id)?.push({ points, neighborStateId: source.id });
      }
    }
  }
  for (const state of states) {
    if (!state.enabled) continue;
    state.borderSegments = borderGroups.get(state.id) || [];
    layoutStateBorderDecor(state, seed);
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
    if (state.boundaries?.inner?.length > 2) {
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

  // 仅建立关卡路径与共享边界的覆盖关联；原始路径、地形格和关隘数据保持不变。
  attachBarrierBorderCoverage(states);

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
      ringShape: state.ringShape || "organic",
      outerShape: state.outerShape,
      innerShape: state.innerShape,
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
    if (value.startsWith("builtin:") || value.startsWith("upload:") || value.startsWith("v52:")) found.add(value);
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
    ...(a.src ? { src: a.src } : {}),
    ...(a.resType ? {
      resType: a.resType,
      level: a.level,
      appearance: a.appearance,
      resourceIds: a.resourceIds,
      resourceType: a.resourceType,
      mixed: a.mixed === true,
      anchorCocos: a.anchorCocos,
      anchorPixel: a.anchorPixel,
      anchorSource: a.anchorSource,
      worldScale: a.worldScale,
      sourceColorRect: a.sourceColorRect,
      sha256: a.sha256,
      source: "stardust-v52",
    } : {}),
    ...(embedImages && a.dataUrl && !a.src ? { dataUrl: a.dataUrl } : {}),
    ...(embedImages && a.dataUrl?.startsWith?.("data:") ? { dataUrl: a.dataUrl } : {}),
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
      note: "1250×1250 方形全部归属州域，等距投影为完整菱形；仅最外层是固定菱形，内层为不规则闭合边界。radius/halfExtent 保留为面积等效尺度，outerCircumradius 为实际最大外接半径。",
    },
    worldShape: "square-iso-diamond",
    renderLayers: {
      order: ["base-ground", "detail-noise", "state-border-mountain-river", "resource-levels-2-9", "cities-roads-labels"],
      baseGround: "state.firstAsset；铺满州内全部格，可按选中州批量设置",
      detailNoise: "state.secondAssets + secondDensity；非等级随机散布",
      border: "每个州对只绘制一种三级地貌：当前编辑州 > 多选州 > 州 ID；borderKind=mountain/river 时强制使用对应类型，auto 时优先采用与本州 barrier 一致的已配置类型，否则取素材表第一种。共享边合并为连续折线，每条链只用一个确定素材；密度只控制峰体/水纹细节。上传素材分类为 mountain/river 才会被识别为对应地貌。",
      barrierDedup: "barrierPaths 原样保留并记录 sharedBorder 覆盖率；对应州对的三级边界可见时，只绘制未重合片段，双方关闭三级边界后关卡隔离带完整恢复。地形码、关隘坐标和通行数据不变。",
      diamondBorders: "project.showDiamondBorders；控制州界/州轮廓细线与选中高亮，不控制逐格网格，也不影响三级山河",
      cellGrid: "project.showCellGrid；控制每格菱形边线和 25 格参考网格，关闭不影响地表填充、州界、三级山河、资源图标或方向编辑标记",
      resources: "resourceBindings.byLevel[2..9]；仅实际资源点绘制完整物件",
      orientation: "v52 PNG 默认正向绘制；anchorPixel=[中心X,底边Y]，禁止额外 Y 翻转；project.cellTransforms 仅对指定格/区域的一级、二级、四级素材施加 90° 旋转或翻转，不改地形码/归属，三级连续边界不逐格变换",
      cellTransforms: project.cellTransforms,
    },
    worldBounds: result.worldBounds,
    stats: result.stats,
    boundary: {
      style: project.boundaryStyle || "natural",
      roughness: project.boundaryRoughness ?? 65,
      innerIrregularity: project.innerIrregularity ?? 72,
      affinity: project.boundaryAffinity ?? 70,
      model: "fixed diamond outer frame + area-calibrated independent organic inner boundaries + area-weighted state partitions + shared noisy sides + geomorph dynamic programming",
      outerShape: "fixed 1250x1250 square; explicit corners; unprojected iso outline is a diamond",
      innerShape: "independent low-frequency seeded organic contours, never concentric squares",
      gateSelection: "lowest local ridge relief for mountain passes / low flow potential for river crossings",
      note: "仅最外圈锁定世界四边；内层轮廓独立不规则并按累计面积校准，相邻州/层共享边界。",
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
      innerCircumradius: s.innerCircumradius,
      ringShape: s.ringShape || "organic",
      outerShape: s.outerShape,
      innerShape: s.innerShape,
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
      borderEnabled: s.borderEnabled,
      borderAssets: s.borderAssets,
      borderKind: s.borderKind || "auto",
      borderDensity: s.borderDensity,
      borderDecor: s.borderDecor || [],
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
        outerShape: r.outerShape,
        innerShape: r.innerShape,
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
