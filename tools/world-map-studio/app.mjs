import {
  ASSET_CATEGORIES,
  BUILTIN_ASSETS,
  MAP_SCHEMA,
  RESOURCE_TYPES,
  appendCellTransform,
  buildExport,
  cellTransformStats,
  classifyBorderAsset,
  createCellTransform,
  createDefaultProject,
  createResourceBindings,
  duplicateStateTerrain,
  generateMap,
  layoutStateBorderDecor,
  migrateResourceBindings,
  resourceAssetId,
  setResourceAssetBinding,
  resetStateSizeToLayer,
  selectBorderKind,
  setLayerCount,
  syncStates,
  updateLayer,
  validateProject,
} from "./core.mjs";
import { MapPreview } from "./preview.mjs";
import {
  deleteAsset as dbDeleteAsset,
  getAllAssets,
  loadProject,
  putAsset,
  readFileAsDataUrl,
  saveProject,
} from "./storage.mjs";

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const LAYER_COLORS = ["#a28a5d", "#668d9d", "#7b8e63", "#9477a7"];
const RESOURCE_OPTIONS = Object.entries(RESOURCE_TYPES).map(([id, name]) => `<option value="${id}">${name}</option>`).join("");

let project = createDefaultProject();
let generated = null;
let selectedStateId = project.states[0]?.id || null;
let selectedStateIds = new Set(project.states[0]?.id ? [project.states[0].id] : []);
let uploadAssets = [];
let v52Assets = [];
let assetDialogMode = "manage";
let assetDialogCategory = "all";
let pickerContext = null;
let pickerSelection = [];
let pendingRender = null;
let dirty = false;
let generatedStructureKey = "";
let saveTimer = null;

let pickedCell = null;
let mapTool = "pan";
let regionRect = null;
let orientationScope = "cell";
let orientationLayer = "all";

const preview = new MapPreview($("#map-canvas"), {
  onSelectState: (id, options = {}) => selectState(id, options),
  onSelectCell: (picked) => locatePickedCell(picked),
  onRegionSelected: (rect) => {
    regionRect = rect;
    orientationScope = "region";
    updateOrientationPanel();
  },
  onHover: (picked) => updateCoordinate(picked),
});

function allAssets() {
  return [...BUILTIN_ASSETS, ...v52Assets, ...uploadAssets];
}

async function loadV52Assets() {
  try {
    const response = await fetch("./assets/v52/resource-assets.json");
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const data = await response.json();
    v52Assets = (data.assets || []).map((asset) => ({ ...asset, dataUrl: asset.dataUrl || asset.src }));
  } catch (error) {
    console.warn("v52 默认资源图加载失败", error);
    v52Assets = [];
    toast("v52 资源索引加载失败，缺失等级暂用占位图", "error");
  }
}

function assetById(id) {
  return allAssets().find((a) => a.id === id);
}

function esc(value) {
  return String(value ?? "").replace(/[&<>"']/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch]));
}

function toast(message, type = "info", duration = 3200) {
  const node = document.createElement("div");
  node.className = `toast ${type}`;
  node.textContent = message;
  $("#toast-stack").append(node);
  setTimeout(() => node.remove(), duration);
}

function downloadBlob(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30000);
}

function safeFilename(name) {
  return (name || "stardust-world-map").replace(/[\\/:*?"<>|\s]+/g, "_").slice(0, 80);
}

function structureKey(sourceProject) {
  // 素材和外观密度只影响绘制，同步到现有结果后不必重建州域、道路或资源点。
  // 其余字段（含土地资源/等级、州参数、种子、层数）仍属于结构输入。
  const copy = structuredClone(sourceProject);
  delete copy.resourceBindings;
  delete copy.exportTerrainStrings;
  delete copy.embedAssets;
  delete copy.showDiamondBorders;
  delete copy.showCellGrid;
  delete copy.cellTransforms;
  for (const state of copy.states || []) {
    delete state.firstAsset;
    delete state.secondAssets;
    delete state.secondDensity;
    delete state.borderEnabled;
    delete state.borderAssets;
    delete state.borderKind;
    delete state.borderDensity;
    delete state.riverAsset;
    delete state.mountainAsset;
    for (const type of state.landTypes || []) {
      for (const level of type.levels || []) {
        delete level.asset;
        delete level.assetOverride;
      }
    }
  }
  return JSON.stringify(copy);
}

function hasStructuralChanges() {
  return !!generated && structureKey(project) !== generatedStructureKey;
}

function markDirty(message = "配置已修改，点击「生成地图」预览") {
  const appearanceOnly = generated && !hasStructuralChanges();
  dirty = !appearanceOnly;
  $("#generate-hint").textContent = appearanceOnly
    ? "素材 / 外观密度已同步到当前结果，可直接导出；地块结构变化仍需重新生成"
    : message;
  $("#generate").classList.toggle("has-changes", dirty);
  clearTimeout(saveTimer);
  $("#save-status").textContent = "正在保存…";
  saveTimer = setTimeout(() => {
    const ok = saveProject(project);
    $("#save-status").textContent = ok ? "已自动保存到本机" : "浏览器存储不可用，请导出工程 JSON";
    $("#save-status").classList.toggle("saved", ok);
  }, 350);
}

function formatArea(value) {
  return Number(value || 0).toLocaleString("zh-CN");
}

function categoryName(category) {
  return ASSET_CATEGORIES.find((c) => c.id === category)?.name || category;
}

function assetsInCategory(assets, category) {
  if (category === "border") return assets.filter((a) => ["border", "mountain", "river"].includes(a.category));
  return assets.filter((a) => a.category === category);
}

function assetThumb(asset, className = "") {
  if (!asset) {
    return `<span class="asset-thumb placeholder ${className}" style="--c1:#554b39;--c2:#25231d"><span>?</span></span>`;
  }
  if (asset.dataUrl) {
    return `<span class="asset-thumb ${className} ${asset.id?.startsWith("v52:") ? "has-alpha" : ""}"><img src="${esc(asset.dataUrl)}" alt="" loading="lazy"></span>`;
  }
  const [c1, c2] = asset.colors || ["#806b49", "#3f3a2e"];
  return `<span class="asset-thumb placeholder ${className}" style="--c1:${c1};--c2:${c2}"></span>`;
}

function assetPicker({ context, category, selected, title }) {
  pickerContext = { ...context, category, title };
  pickerSelection = selected ? [selected] : [];
  assetDialogMode = "pick";
  assetDialogCategory = category || "all";
  renderAssetDialog();
  $("#asset-dialog").showModal();
}

const RESOURCE_SHORT = { 1: "木", 2: "石", 3: "铁", 4: "粮" };

function syncResourceAssetsToResult() {
  if (!generated) return;
  for (const sourceState of project.states) {
    const resultState = generated.states.find((s) => s.id === sourceState.id);
    if (!resultState) continue;
    resultState.firstAsset = sourceState.firstAsset;
    resultState.secondAssets = [...(sourceState.secondAssets || [])];
    resultState.secondDensity = sourceState.secondDensity;
    resultState.borderEnabled = sourceState.borderEnabled !== false;
    resultState.borderAssets = [...(sourceState.borderAssets || [])];
    resultState.borderKind = sourceState.borderKind || "auto";
    resultState.borderDensity = sourceState.borderDensity ?? 38;
    resultState.riverAsset = sourceState.riverAsset;
    resultState.mountainAsset = sourceState.mountainAsset;
    resultState.borderSegments = resultState.borderSegments || [];
    for (const barrier of resultState.barrierPaths || []) {
      if (barrier.kind === "river") barrier.asset = sourceState.riverAsset;
      if (barrier.kind === "mountain") barrier.asset = sourceState.mountainAsset;
    }
    layoutStateBorderDecor(resultState, generated.seed ?? project.seed);
    for (const sourceType of sourceState.landTypes || []) {
      const resultType = resultState.landTypes?.find((t) => t.id === sourceType.id);
      if (!resultType) continue;
      resultType.resource = sourceType.resource;
      for (const sourceLevel of sourceType.levels || []) {
        const resultLevel = resultType.levels?.find((l) => Number(l.level) === Number(sourceLevel.level));
        if (!resultLevel) continue;
        resultLevel.assetOverride = Number(sourceLevel.level) > 1 && sourceLevel.assetOverride === true;
        resultLevel.asset = Number(sourceLevel.level) === 1
          ? null
          : resultLevel.assetOverride
            ? sourceLevel.asset
            : resourceAssetId(project, sourceType.resource, sourceLevel.level);
      }
    }
  }
  preview.setAssets(allAssets());
}

function renderResourceBindings() {
  if (!project.resourceBindings?.byLevel) project.resourceBindings = createResourceBindings();
  const host = $("#resource-bindings");
  host.innerHTML = `<div class="resource-matrix-scroll"><div class="resource-matrix">
    <div class="resource-corner">v52 / 等级</div>
    ${Array.from({ length: 9 }, (_, i) => `<div class="resource-level-head">${i + 1}</div>`).join("")}
    ${Object.entries(RESOURCE_TYPES).map(([resource, name]) => `
      <button type="button" class="resource-name resource-${resource}" data-bind-all-resource="${resource}" title="选择一张图片应用到${esc(name)}全部 2–9 级；1 级始终使用第一层基础地"><b>${RESOURCE_SHORT[resource]}</b><span>${esc(name)}·2–9</span></button>
      ${Array.from({ length: 9 }, (_, i) => {
        const level = i + 1;
        if (level === 1) {
          return `<span class="resource-binding-cell resource-base-lock" title="Lv1 不是资源物件；四类土地均使用所在州的第一层基础地"><span>基础</span><small>L1</small></span>`;
        }
        const assetId = resourceAssetId(project, Number(resource), level);
        const asset = assetById(assetId);
        const isV52 = assetId?.startsWith("v52:");
        const title = `${name} Lv.${level} · ${asset?.name || "自定义图片"}${asset?.mixed ? " · 混合产出，仅按 manifest 主资源映射" : ""}`;
        return `<button type="button" class="resource-binding-cell resource-${resource} ${asset?.dataUrl ? "has-image" : "is-placeholder"} ${pickedCell && Number(pickedCell.level) === Number(level) && Number(pickedCell.resource) === Number(resource) ? "is-located" : ""}" data-bind-resource="${resource}" data-bind-level="${level}" title="${esc(title)}" aria-label="绑定${name} ${level}级图片">
          ${asset?.dataUrl ? `<img src="${esc(asset.dataUrl)}" alt="" loading="lazy">` : `<span class="resource-placeholder-icon">${RESOURCE_SHORT[resource]}</span>`}
          <small>${isV52 && asset?.resType ? asset.resType : level}</small>
        </button>`;
      }).join("")}
    `).join("")}
  </div></div>
  <div class="resource-binding-actions">
    <button class="text-button" id="reset-resource-bindings" type="button">恢复 v52 默认映射</button>
    <span>L1 跟随州基础地；数字为 res_type</span>
  </div>`;

  $$('[data-bind-all-resource]', host).forEach((button) => button.addEventListener("click", () => {
    const resource = Number(button.dataset.bindAllResource);
    assetPicker({
      context: { kind: "resourceAll", resource },
      category: "land",
      selected: resourceAssetId(project, resource, 2),
      title: `选择${RESOURCE_TYPES[resource]}图片，应用到 2–9 级（1 级跟随基础地）`,
    });
  }));
  $$('[data-bind-resource]', host).forEach((button) => button.addEventListener("click", () => {
    const resource = Number(button.dataset.bindResource);
    const level = Number(button.dataset.bindLevel);
    assetPicker({
      context: { kind: "resourceLevel", resource, level },
      category: "land",
      selected: resourceAssetId(project, resource, level),
      title: `选择${RESOURCE_TYPES[resource]} Lv.${level} 地块图片`,
    });
  }));
  $("#reset-resource-bindings")?.addEventListener("click", () => {
    project.resourceBindings = createResourceBindings();
    for (const state of project.states) {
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
    renderResourceBindings();
    renderStateEditor();
    syncResourceAssetsToResult();
    markDirty("已恢复 v52 默认映射；1 级始终跟随州基础地");
  });
}

function renderTop() {
  $("#project-name").value = project.name || "";
  $("#seed").value = project.seed;
  $("#auto-roads").checked = project.autoRoads !== false;
  const boundaryStyle = project.boundaryStyle || "natural";
  $$("#boundary-style-segment button").forEach((b) => b.classList.toggle("active", b.dataset.boundary === boundaryStyle));
  $("#boundary-style-label").textContent = boundaryStyle === "natural" ? "自然噪声曲线" : "直径向边对照";
  $("#boundary-roughness").value = String(project.boundaryRoughness ?? 65);
  $("#boundary-roughness-value").textContent = `${project.boundaryRoughness ?? 65}%`;
  $("#inner-irregularity").value = String(project.innerIrregularity ?? 72);
  $("#inner-irregularity-value").textContent = `${project.innerIrregularity ?? 72}%`;
  $("#boundary-affinity").value = String(project.boundaryAffinity ?? 70);
  $("#boundary-affinity-value").textContent = `${project.boundaryAffinity ?? 70}%`;
  $("#resource-density").value = String(project.resourceNodeDensity ?? 0.5);
  $("#resource-density-value").textContent = `${project.resourceNodeDensity ?? 0.5}%`;
  $("#export-terrain").checked = project.exportTerrainStrings !== false;
  $("#embed-assets").checked = project.embedAssets !== false;
  $("#show-diamond-borders").checked = project.showDiamondBorders !== false;
  preview.setShow("diamondBorders", project.showDiamondBorders !== false);
  $("#show-cell-grid").checked = project.showCellGrid !== false;
  preview.setShow("cellGrid", project.showCellGrid !== false);
  $("#road-width").value = String(project.roadWidth || 1);
  $$("#layer-count-segment button").forEach((b) => b.classList.toggle("active", Number(b.dataset.layers) === project.layerCount));
  $("#asset-count").textContent = uploadAssets.length;
  renderRoadPicker();
}

function renderRoadPicker() {
  const asset = assetById(project.roadAsset);
  $("#road-asset-picker").innerHTML = `${assetThumb(asset)}<span class="asset-picker-copy"><b>${esc(asset?.name || "选择道路素材")}</b><small>道路贴图</small></span><span class="pick-arrow">▾</span>`;
}

function renderLayers() {
  $("#layer-list").innerHTML = project.layers.map((layer, index) => `
    <article class="layer-card ${pickedCell?.layerId === layer.id ? "is-located-layer" : ""}" data-layer-card="${esc(layer.id)}" id="layer-card-${esc(layer.id)}" style="--layer-color:${LAYER_COLORS[index % LAYER_COLORS.length]}">
      <div class="layer-card-head">
        <i class="layer-swatch"></i>
        <div class="layer-card-title"><b>${esc(layer.name)}</b><small>${layer.kind === "spawn" ? "出生州" : layer.kind === "resource" ? "资源州" : "核心州"} · 内层边界布关</small></div>
        <span class="layer-total">${layer.count} 州${generated?.stats.layerAreas?.[layer.id] ? `<small>均 ${formatArea(generated.stats.layerAreas[layer.id].average)} 格</small>` : ""}</span>
      </div>
      <div class="layer-fields">
        <label><span>州数量</span><input data-layer-id="${layer.id}" data-layer-key="count" type="number" min="1" max="24" value="${layer.count}"></label>
        <label><span>默认州大小 %</span><input data-layer-id="${layer.id}" data-layer-key="size" type="number" min="20" max="220" value="${layer.size}"></label>
        <label><span>关卡 / 州</span><input data-layer-id="${layer.id}" data-layer-key="passCount" type="number" min="0" max="8" value="${layer.passCount}" ${layer.kind === "core" && layer.count <= 1 ? "disabled" : ""}></label>
        <label><span>城池 / 州</span><input data-layer-id="${layer.id}" data-layer-key="cityCount" type="number" min="1" max="12" value="${layer.cityCount}"></label>
        <label><span>最低城级</span><input data-layer-id="${layer.id}" data-layer-key="levelMin" type="number" min="1" max="10" value="${layer.levelMin}"></label>
        <label><span>最高城级</span><input data-layer-id="${layer.id}" data-layer-key="levelMax" type="number" min="1" max="10" value="${layer.levelMax}"></label>
      </div>
    </article>`).join("");

  $$("#layer-list input[data-layer-key]").forEach((input) => {
    input.addEventListener("change", () => {
      const layer = project.layers.find((l) => l.id === input.dataset.layerId);
      if (!layer) return;
      updateLayer(project, layer.id, { [input.dataset.layerKey]: Number(input.value) });
      if (input.dataset.layerKey === "size") {
        toast("层默认大小已更新；标记为“独立”的州保持手动值", "info", 3000);
      }
      if (layer.levelMin > layer.levelMax && input.dataset.layerKey === "levelMin") {
        updateLayer(project, layer.id, { levelMax: layer.levelMin });
      }
      if (!project.states.some((s) => s.id === selectedStateId)) selectedStateId = project.states[0]?.id;
      renderLayers();
      renderStateOptions();
      renderStateEditor();
      markDirty();
    });
  });
}

function renderCityLevels() {
  $("#city-levels").innerHTML = project.cityLevels.map((row, index) => `
    <div class="city-level-row">
      <span class="level-number">Lv.${row.level}</span>
      <select data-city-level="${index}" title="Lv.${row.level} 城池素材">
        ${allAssets().filter((a) => a.category === "city").map((a) => `<option value="${a.id}" ${a.id === row.asset ? "selected" : ""}>${esc(a.name)}</option>`).join("")}
      </select>
      <input data-city-scale="${index}" type="number" min="0.35" max="3" step="0.05" value="${row.scale}" title="缩放" aria-label="Lv.${row.level} 缩放">
    </div>`).join("");
  $$('[data-city-level]').forEach((select) => select.addEventListener("change", () => {
    project.cityLevels[Number(select.dataset.cityLevel)].asset = select.value;
    markDirty();
  }));
  $$('[data-city-scale]').forEach((input) => input.addEventListener("change", () => {
    const row = project.cityLevels[Number(input.dataset.cityScale)];
    row.scale = Math.max(0.35, Math.min(3, Number(input.value) || 1));
    input.value = row.scale;
    markDirty();
  }));
}

function renderStateOptions() {
  const select = $("#state-select");
  const current = selectedStateId;
  select.innerHTML = project.layers.map((layer) => {
    const states = project.states.filter((s) => s.layerId === layer.id);
    return `<optgroup label="${esc(layer.name)}">${states.map((s) => `<option value="${s.id}" ${s.id === current ? "selected" : ""}>${esc(s.name)}${s.enabled === false ? "（已停用）" : ""}</option>`).join("")}</optgroup>`;
  }).join("");
  if (!project.states.some((s) => s.id === selectedStateId)) selectedStateId = project.states.find((s) => s.enabled)?.id || project.states[0]?.id;
  select.value = selectedStateId;
  preview.setSelectedState(selectedStateId);
  preview.setSelectedStates([...selectedStateIds]);
}

function targetStates() {
  const current = project.states.find((s) => s.id === selectedStateId);
  const states = project.states.filter((s) => selectedStateIds.has(s.id));
  // 当前编辑州必须始终在范围内，防止界面显示 A 州却只修改 B 州。
  if (current && !states.some((s) => s.id === current.id)) states.unshift(current);
  return states.length ? states : [current].filter(Boolean);
}

function selectOnlyState(id) {
  selectedStateId = id;
  selectedStateIds = new Set([id]);
}

function currentState() {
  const config = project.states.find((s) => s.id === selectedStateId) || null;
  if (!config) return null;
  const generatedState = generated?.states.find((s) => s.id === config.id);
  return {
    ...config,
    areaCells: generatedState?.areaCells || null,
    boundaryModel: generatedState?.boundaryModel || (project.boundaryStyle === "geometric" ? "geometric" : "natural"),
  };
}

function singlePicker(field, category, title) {
  const state = currentState();
  const asset = assetById(state[field]);
  return `<button class="asset-picker" data-pick-single="${field}" data-category="${category}" data-title="${esc(title)}" type="button">
    ${assetThumb(asset)}
    <span class="asset-picker-copy"><b>${esc(asset?.name || "选择素材")}</b><small>${esc(categoryName(category))}</small></span>
    <span class="pick-arrow">▾</span>
  </button>`;
}

function renderStateScope() {
  const selected = targetStates();
  return `<section class="state-group state-scope">
    <div class="group-title"><h3>地块应用范围</h3><span id="scope-count">已选 ${selected.length} 州</span></div>
    <p class="inline-note">勾选多个州后，一级底图、二级杂色、三级州界山河和四级等级图会批量应用；州名、大小、城池数量等仍只编辑当前州。</p>
    <div class="scope-actions">
      <button class="text-button" data-scope-all="filtered" type="button">全选当前层</button>
      <button class="text-button" data-scope-all="all" type="button">全选各州</button>
      <button class="text-button" data-scope-none type="button">仅当前州</button>
    </div>
    <div class="state-scope-list">${project.states.map((s) => `<label class="scope-state ${s.id === selectedStateId ? "is-current" : ""}">
      <input type="checkbox" data-scope-state="${esc(s.id)}" ${selectedStateIds.has(s.id) || s.id === selectedStateId ? "checked" : ""} ${s.id === selectedStateId ? "disabled title=\"当前编辑州始终包含在应用范围内；切换当前州后可调整\"" : ""}>
      <span>${esc(s.name)}</span><small>${esc(s.layerId)}</small>
    </label>`).join("")}</div>
  </section>`;
}

function renderMultiAssets(state, field = "secondAssets", category = "layer2", label = "二级") {
  const assets = state[field] || [];
  return `<div class="multi-asset-box">
    <div class="multi-asset-list">${assets.map((id) => {
      const a = assetById(id);
      return `<span class="asset-chip" title="${esc(a?.name || id)}">${a?.dataUrl || a?.src ? `<img src="${esc(a.dataUrl || a.src)}" alt="">` : `<span class="chip-fallback" style="background:${a?.colors?.[0] || "#555"}"></span>`}<button type="button" data-remove-multi="${esc(field)}" data-asset-id="${esc(id)}" aria-label="移除">×</button></span>`;
    }).join("") || `<span class="inline-note">尚未选择${label}素材</span>`}</div>
    <button class="add-asset-mini" type="button" data-pick-multi="${esc(field)}" data-category="${esc(category)}">＋ 上传 / 选择多张图片</button>
  </div>`;
}

function locatedLevelForType(state, type) {
  if (!pickedCell || pickedCell.stateId !== state.id || Number(pickedCell.level) === 1) return null;
  if (pickedCell.typeId !== type.id && pickedCell.typeIndex !== state.landTypes.indexOf(type)) return null;
  const levels = type.levels.filter((l) => Number(l.level) >= 2);
  if (levels.some((l) => Number(l.level) === Number(pickedCell.level))) return Number(pickedCell.level);
  return levels.sort((a, b) => Math.abs(Number(a.level) - pickedCell.level) - Math.abs(Number(b.level) - pickedCell.level))[0]?.level ?? null;
}

function renderLandTypes(state) {
  return state.landTypes.map((type) => {
    const locatedLevel = locatedLevelForType(state, type);
    const visibleLevels = type.levels
      .map((level, levelIndex) => ({ level, levelIndex }))
      .filter(({ level }) => Number(level.level) >= 2 && Number(level.level) <= 9);
    return `
    <article class="land-type-card ${locatedLevel ? "is-located-type" : ""}" data-land-type="${esc(type.id)}" id="land-type-${esc(type.id)}">
      <div class="land-type-head">
        <input data-land-name="${esc(type.id)}" value="${esc(type.name)}" aria-label="土地类型名称">
        <select data-land-resource="${esc(type.id)}" aria-label="主资源">${RESOURCE_OPTIONS.replace(`value="${type.resource}"`, `value="${type.resource}" selected`)}</select>
        <button class="icon-button" data-remove-land-type="${esc(type.id)}" type="button" title="删除土地类型" ${state.landTypes.length <= 1 ? "disabled" : ""}>×</button>
      </div>
      <div class="land-levels">
        ${visibleLevels.map(({ level, levelIndex }) => `
          <div class="land-level-row ${locatedLevel === Number(level.level) ? "is-located" : ""}" data-level-index="${levelIndex}" data-type-id="${esc(type.id)}" data-level="${Number(level.level)}" id="land-row-${esc(type.id)}-${Number(level.level)}">
            <select class="level-number-select" data-land-level-number="${esc(type.id)}" data-level-index="${levelIndex}" aria-label="土地等级">
              ${[2,3,4,5,6,7,8,9].map((lv) => `<option value="${lv}" ${lv === level.level ? "selected" : ""}>Lv.${lv}</option>`).join("")}
            </select>
            <button class="asset-picker" ${Number(level.level) === 1 ? 'data-pick-base-ground="1"' : `data-pick-land="${esc(type.id)}" data-level-index="${levelIndex}"`} type="button" title="${Number(level.level) === 1 ? "Lv1 使用本州第一层基础地，点击跳转选择" : level.assetOverride === true ? "州级单独覆盖，点击换图" : "跟随全局资源绑定，点击可单独覆盖"}">
              ${Number(level.level) === 1
        ? `<span class="asset-thumb placeholder"><span class="resource-placeholder-icon">基</span></span>
              <span class="asset-picker-copy"><b>第一层基础地</b><small>四类共用 · 点击编辑</small></span>`
        : `${assetThumb(assetById(level.asset))}
              <span class="asset-picker-copy"><b>${esc(assetById(level.asset)?.name || "选择等级素材")}</b><small>${level.assetOverride === true ? "州级覆盖" : "跟随四级资源库"}</small></span>`}
              <span class="pick-arrow">▾</span>
            </button>
            <span class="land-level-actions">
              <button class="remove-level" data-reset-land-asset="${esc(type.id)}" data-level-index="${levelIndex}" type="button" title="恢复跟随全局资源库" ${level.assetOverride !== true ? "disabled" : ""}>↺</button>
              <button class="remove-level" data-remove-land-level="${esc(type.id)}" data-level-index="${levelIndex}" type="button" title="删除等级" ${type.levels.length <= 1 ? "disabled" : ""}>×</button>
            </span>
          </div>`).join("")}
        <div class="land-level-footer">
          <button class="add-level" data-add-land-level="${esc(type.id)}" type="button">＋ 添加等级</button>
          <select data-new-level="${esc(type.id)}" class="new-level-select" aria-label="新等级">
            ${[2,3,4,5,6,7,8,9].filter((lv) => !type.levels.some((l) => l.level === lv)).map((lv) => `<option value="${lv}">Lv.${lv}</option>`).join("")}
          </select>
        </div>
      </div>
    </article>`;
  }).join("");
}

function renderStateEditor() {
  const state = currentState();
  const host = $("#state-editor");
  if (!state) {
    host.innerHTML = `<div class="asset-empty">请先在左侧添加州。</div>`;
    return;
  }
  host.innerHTML = `
    ${renderStateScope()}
    <section class="state-group">
      <div class="state-basic-grid">
        <label class="wide"><span>州名称 ${state.areaCells ? `<b class="size-mode follow">实测 ${formatArea(state.areaCells)} 格</b>` : ""}</span><input id="state-name" value="${esc(state.name)}"></label>
        <label><span>大小 % ${state.sizeOverride === true ? "<b class=\"size-mode\">独立</b>" : "<b class=\"size-mode follow\">跟随层</b>"}</span><input id="state-size" type="number" min="20" max="220" value="${state.size}"></label>
        <label><span>关卡数</span><input id="state-passes" type="number" min="0" max="8" value="${state.passCount}" ${project.layers.find((l) => l.id === state.layerId)?.kind === "core" && project.layers.find((l) => l.id === state.layerId)?.count <= 1 ? "disabled" : ""}></label>
        <label><span>城池数</span><input id="state-cities" type="number" min="1" max="12" value="${state.cityCount}"></label>
        <label><span>最低城级</span><input id="state-level-min" type="number" min="1" max="10" value="${state.levelMin}"></label>
        <label><span>最高城级</span><input id="state-level-max" type="number" min="1" max="10" value="${state.levelMax}"></label>
        <label class="enabled-toggle wide"><input id="state-enabled" type="checkbox" ${state.enabled !== false ? "checked" : ""}>启用此州并生成地块</label>
      </div>
    </section>

    <section class="state-group orientation-panel" id="orientation-panel">
      <div class="group-title"><h3>地图定位与方向调整</h3><span id="orientation-op-count">0 次操作</span></div>
      <div id="picked-cell-info" class="picked-cell-info">尚未点击地块。点击地图后自动定位州、层级、资源、等级和素材。</div>
      <div class="orientation-scope-row" role="group" aria-label="方向调整范围">
        <button type="button" data-orientation-scope="cell" class="${orientationScope === "cell" ? "active" : ""}">当前格</button>
        <button type="button" data-orientation-scope="region" class="${orientationScope === "region" ? "active" : ""}">框选区域</button>
        <button type="button" data-orientation-scope="states" class="${orientationScope === "states" ? "active" : ""}">所选州</button>
      </div>
      <div class="orientation-scope-row" role="group" aria-label="方向调整图层">
        <button type="button" data-orientation-layer="all" class="${orientationLayer === "all" ? "active" : ""}">一+二+四级</button>
        <button type="button" data-orientation-layer="base" class="${orientationLayer === "base" ? "active" : ""}">一级</button>
        <button type="button" data-orientation-layer="detail" class="${orientationLayer === "detail" ? "active" : ""}">二级</button>
        <button type="button" data-orientation-layer="resource" class="${orientationLayer === "resource" ? "active" : ""}">四级</button>
      </div>
      <div class="orientation-actions">
        <button class="btn" type="button" data-transform="rotate-ccw" title="逆时针旋转 90°">↺ 90°</button>
        <button class="btn" type="button" data-transform="rotate-cw" title="顺时针旋转 90°">↻ 90°</button>
        <button class="btn" type="button" data-transform="flip-x" title="左右翻转">↔ 左右</button>
        <button class="btn" type="button" data-transform="flip-y" title="上下翻转">↕ 上下</button>
        <button class="btn" type="button" data-transform="reset">还原</button>
        <button class="btn" type="button" id="undo-cell-transform">撤销上次</button>
      </div>
      <div class="orientation-actions secondary">
        <button class="text-button" type="button" id="clear-cell-transforms">清空全部方向调整</button>
        <span id="orientation-range">范围：当前点击格</span>
      </div>
      <p class="inline-note">方向只改变一/二/四级素材外观，不改州界、资源归属、资源点、道路、城池或地形码；三级连续山河不逐格旋转。先点“框选区域”，再在地图拖框；州范围会按实际州域裁剪。</p>
    </section>

    <section class="state-group">
      <div class="group-title"><h3>一级底图 · 基础地面</h3><span>${targetStates().length} 州应用</span></div>
      <div id="layer-base-field" class="map-locate-target ${pickedCell?.stateId === state.id && Number(pickedCell.level) === 1 ? "is-located" : ""}">${singlePicker("firstAsset", "layer1", "选择一级基础底图")}</div>
      <p class="inline-note">最先绘制的背景，铺满所选州的全部格；它不是 2–9 级资源图。多选州后在此换图会批量应用。</p>
    </section>

    <section class="state-group">
      <div class="group-title"><h3>二级底图 · 杂色 / 阴影</h3><span>非等级 · 随机散布</span></div>
      <div id="layer-detail-field" class="map-locate-target">${renderMultiAssets(state)}</div>
      <label class="range-field"><span class="field-label" style="margin:0">出现比例（所选州同步）</span><input id="second-density" type="range" min="0" max="100" value="${state.secondDensity}"><output>${state.secondDensity}%</output></label>
      <p class="inline-note">在一级底图之后、三级山河之前绘制；不按土地等级，不铺满整州。可选择多种凹凸、阴影、杂色地块。</p>
    </section>

    <section class="state-group">
      <div class="group-title"><h3>三级图集 · 州界山脉 / 河流</h3><span>替换州界视觉</span></div>
      <label class="enabled-toggle"><input id="border-enabled" type="checkbox" ${state.borderEnabled !== false ? "checked" : ""}>沿州间边界绘制（关闭后恢复独立关卡隔离带）</label>
      <label class="range-field border-kind-field"><span class="field-label" style="margin:0">三级地貌类型</span><select id="border-kind">
        <option value="auto" ${(state.borderKind || "auto") === "auto" ? "selected" : ""}>跟随关卡隔离方式 / 素材顺序</option>
        <option value="mountain" ${state.borderKind === "mountain" ? "selected" : ""}>只画山脉（使用山体素材）</option>
        <option value="river" ${state.borderKind === "river" ? "selected" : ""}>只画河流（使用河流素材）</option>
      </select></label>
      <div id="layer-border-field" class="map-locate-target">${renderMultiAssets(state, "borderAssets", "border", "三级州界")}</div>
      <div class="border-upload-row">
        <button class="text-button" type="button" data-border-upload-kind="mountain">＋ 上传并替换山图</button>
      </div>
      <p class="border-kind-warning" id="border-kind-warning"></p>
      <label class="range-field"><span class="field-label" style="margin:0">峰体 / 水纹疏密</span><input id="border-density" type="range" min="0" max="100" value="${state.borderDensity ?? 38}"><output>${state.borderDensity ?? 38}%</output></label>
      <p class="inline-note">上传入口：点下方“上传并替换山图”会移除当前选中州的旧山体、保留河流；本级“＋上传 / 选择多张图片”则是追加素材。弹窗中选图并点“使用所选素材”，山图分类必须为“山体”。选“只画山脉”后不会再被河流隔离配置覆盖；同一对州仍只画一种地貌，当前州优先；关卡隔离带重合段不重复绘制。</p>
    </section>

    <section class="state-group">
      <div class="group-title"><h3>四级及以上 · Lv2–9 土地</h3><button class="text-button" id="add-land-type" type="button">＋ 新建类型</button></div>
      <p class="inline-note">最后绘制：仅在实际资源点叠加等级物件；普通等级格保留一级底图与轻量等级色点。批量应用时同步到所选州的同 ID 土地类型/等级。</p>
      ${renderLandTypes(state)}
      <p class="inline-note">生成时按噪声选择类型与等级；导出等级码兼容资源地 1–9 级，1 级对应 11/12。</p>
    </section>

    <section class="state-group">
      <div class="group-title"><h3>关卡隔离带</h3><span>预留关卡缺口</span></div>
      <div class="state-basic-grid">
        <label class="wide"><span>隔离方式</span><select id="state-barrier">
          <option value="river" ${state.barrier === "river" ? "selected" : ""}>河流 / 水域</option>
          <option value="mountain" ${state.barrier === "mountain" ? "selected" : ""}>山脉 / 山体</option>
          <option value="none" ${state.barrier === "none" ? "selected" : ""}>不生成隔离带</option>
        </select></label>
      </div>
      <div id="barrier-asset-field" style="margin-top:8px">
        ${state.barrier === "mountain" ? singlePicker("mountainAsset", "mountain", "选择山体素材") : singlePicker("riverAsset", "river", "选择河流素材")}
      </div>
      <label class="range-field"><span class="field-label" style="margin:0">隔离带宽度</span><input id="barrier-density" type="range" min="20" max="100" value="${state.barrierDensity}"><output>${state.barrierDensity}%</output></label>
      <p class="inline-note">${state.boundaryModel === "natural" || (!generated && (project.boundaryStyle || "natural") === "natural") ? "隔离带沿自然内边界折线生成，山口/渡口从低地貌阻力点选取并保留通道；" : "当前为规则几何对比模式；"}宽度同时影响导出的水面/山体格，替换服务端前仍需核对通路。</p>
    </section>

    <div class="state-actions">
      <button class="btn" id="reset-state-size" type="button" ${state.sizeOverride !== true ? "disabled" : ""}>大小恢复跟随层</button>
      <button class="btn" id="copy-terrain-layer" type="button">地形复制到同层</button>
      <button class="btn" id="copy-terrain-all" type="button">地形复制到全部州</button>
    </div>`;

  const borderWarning = $("#border-kind-warning");
  if (borderWarning) {
    const kind = selectBorderKind(state, (id) => classifyBorderAsset(id, allAssets()));
    const wanted = state.borderKind || "auto";
    const mountainCount = (state.borderAssets || []).filter((id) => classifyBorderAsset(id, allAssets()) === "mountain").length;
    const riverCount = (state.borderAssets || []).filter((id) => classifyBorderAsset(id, allAssets()) === "river").length;
    if (wanted !== "auto" && !kind) {
      borderWarning.textContent = `当前选择“只画${wanted === "mountain" ? "山脉" : "河流"}”，但已选素材中没有对应类型，三级边界不会显示。请点击下方上传入口，或把已有素材加入当前州。`;
    } else {
      borderWarning.textContent = `本州解析：${kind === "mountain" ? "山脉" : kind === "river" ? "河流" : "不绘制"}；已选 ${mountainCount} 个山体素材、${riverCount} 个河流素材。实际每条共享边仍按州对优先级只画一种。`;
    }
    borderWarning.classList.add("visible");
  }
  bindStateEditor();
}

function bindStateEditor() {
  const state = project.states.find((s) => s.id === selectedStateId);
  if (!state) return;
  bindOrientationControls();
  const on = (id, event, fn) => $(id)?.addEventListener(event, fn);
  $$('[data-scope-state]').forEach((checkbox) => checkbox.addEventListener("change", () => {
    const id = checkbox.dataset.scopeState;
    if (checkbox.checked) selectedStateIds.add(id);
    else selectedStateIds.delete(id);
    if (!selectedStateIds.size) selectedStateIds.add(state.id);
    $("#scope-count").textContent = `已选 ${targetStates().length} 州`;
    preview.setSelectedStates([...selectedStateIds]);
    $$('[data-scope-state]').forEach((input) => {
      input.checked = selectedStateIds.has(input.dataset.scopeState);
    });
  }));
  $$('[data-scope-all]').forEach((button) => button.addEventListener("click", () => {
    const layerId = project.states.find((s) => s.id === selectedStateId)?.layerId;
    selectedStateIds = new Set(project.states
      .filter((s) => button.dataset.scopeAll === "all" || s.layerId === layerId)
      .map((s) => s.id));
    preview.setSelectedStates([...selectedStateIds]);
    renderStateEditor();
    toast(`地块应用范围：已选 ${selectedStateIds.size} 州`, "info");
  }));
  $('[data-scope-none]')?.addEventListener("click", () => {
    selectedStateIds = new Set([state.id]);
    preview.setSelectedStates([...selectedStateIds]);
    renderStateEditor();
  });
  on("#state-name", "input", (e) => { state.name = e.target.value; markDirty(); });
  on("#state-name", "change", renderStateOptions);
  on("#state-size", "change", (e) => {
    state.size = Math.max(20, Math.min(220, Number(e.target.value) || 100));
    state.sizeOverride = true;
    renderStateEditor();
    markDirty("单州大小已独立调整，点击「生成地图」查看实际面积");
  });
  on("#reset-state-size", "click", () => {
    resetStateSizeToLayer(project, state.id);
    renderStateEditor();
    markDirty("州大小已恢复跟随层默认，点击「生成地图」");
  });
  on("#state-passes", "change", (e) => { state.passCount = Number(e.target.value); markDirty(); });
  on("#state-cities", "change", (e) => { state.cityCount = Number(e.target.value); markDirty(); });
  on("#state-level-min", "change", (e) => {
    state.levelMin = Math.min(10, Math.max(1, Number(e.target.value)));
    if (state.levelMin > state.levelMax) state.levelMax = state.levelMin;
    renderStateEditor(); markDirty();
  });
  on("#state-level-max", "change", (e) => {
    state.levelMax = Math.min(10, Math.max(1, Number(e.target.value)));
    if (state.levelMax < state.levelMin) state.levelMin = state.levelMax;
    renderStateEditor(); markDirty();
  });
  on("#state-enabled", "change", (e) => { state.enabled = e.target.checked; renderStateOptions(); markDirty(); });
  on("#second-density", "input", (e) => {
    const value = Number(e.target.value);
    for (const target of targetStates()) target.secondDensity = value;
    e.target.nextElementSibling.textContent = `${value}%`;
    syncResourceAssetsToResult();
    markDirty(`二级杂色密度已应用到 ${targetStates().length} 个选中州`);
  });
  on("#border-density", "input", (e) => {
    const value = Number(e.target.value);
    for (const target of targetStates()) target.borderDensity = value;
    e.target.nextElementSibling.textContent = `${value}%`;
    syncResourceAssetsToResult();
    markDirty(`三级峰体 / 水纹间距已应用到 ${targetStates().length} 个选中州；连续基底始终覆盖完整边界`);
  });
  on("#border-enabled", "change", (e) => {
    for (const target of targetStates()) target.borderEnabled = e.target.checked;
    renderStateEditor();
    syncResourceAssetsToResult();
    markDirty(`三级州界绘制已${e.target.checked ? "开启" : "关闭"}，应用到 ${targetStates().length} 州`);
  });
  on("#border-kind", "change", (e) => {
    for (const target of targetStates()) target.borderKind = e.target.value;
    renderStateEditor();
    syncResourceAssetsToResult();
    const label = { auto: "跟随关卡隔离方式", mountain: "只画山脉", river: "只画河流" }[e.target.value];
    markDirty(`三级地貌已设为「${label}」，应用到 ${targetStates().length} 个选中州`);
  });
  $$('[data-border-upload-kind]').forEach((button) => button.addEventListener("click", () => {
    const kind = button.dataset.borderUploadKind;
    assetPicker({
      context: { kind: "stateMulti", stateId: state.id, field: "borderAssets", borderKind: kind },
      category: kind,
      selected: null,
      title: kind === "mountain" ? "上传 / 选择自定义山图并用于三级州界" : "上传 / 选择河流图并用于三级州界",
    });
  }));
  on("#barrier-density", "input", (e) => {
    state.barrierDensity = Number(e.target.value);
    e.target.nextElementSibling.textContent = `${state.barrierDensity}%`;
    markDirty();
  });
  on("#state-barrier", "change", (e) => { state.barrier = e.target.value; renderStateEditor(); markDirty(); });
  on("#add-land-type", "click", () => {
    const n = state.landTypes.length + 1;
    state.landTypes.push({
      id: `type-${Date.now().toString(36)}-${n}`,
      key: `custom${n}`,
      name: `新土地 ${n}`,
      resource: ((n - 1) % 4) + 1,
      levels: [{ level: 1, asset: null }, { level: 2, asset: resourceAssetId(project, ((n - 1) % 4) + 1, 2) }],
    });
    renderStateEditor(); markDirty();
  });
  on("#copy-terrain-layer", "click", () => {
    duplicateStateTerrain(project, state.id, state.layerId);
    toast(`已将「${state.name}」的各地块层与隔离带配置复制到同层其他州`, "success");
    markDirty();
  });
  on("#copy-terrain-all", "click", () => {
    duplicateStateTerrain(project, state.id);
    toast(`已复制到全部州；城池数量与等级区间保持各州独立`, "success");
    markDirty();
  });

  $$('[data-pick-single]', $("#state-editor")).forEach((button) => button.addEventListener("click", () => {
    const field = button.dataset.pickSingle;
    assetPicker({
      context: { kind: "stateField", stateId: state.id, field },
      category: button.dataset.category,
      selected: state[field],
      title: button.dataset.title,
    });
  }));
  $$('[data-pick-multi]').forEach((button) => button.addEventListener("click", () => {
    const field = button.dataset.pickMulti;
    const category = button.dataset.category || (field === "borderAssets" ? "border" : "layer2");
    assetPicker({
      context: { kind: "stateMulti", stateId: state.id, field, multiple: true },
      category,
      selected: null,
      title: field === "borderAssets" ? "选择三级州界山脉 / 河流（可多选）" : "选择二级杂色 / 阴影地块（可多选）",
    });
  }));
  $$('[data-remove-multi]').forEach((button) => button.addEventListener("click", () => {
    const field = button.dataset.removeMulti;
    const assetId = button.dataset.assetId;
    for (const target of targetStates()) target[field] = (target[field] || []).filter((id) => id !== assetId);
    renderStateEditor();
    syncResourceAssetsToResult();
    markDirty(`已从 ${targetStates().length} 个选中州移除素材`);
  }));
  $$('[data-pick-base-ground]').forEach((button) => button.addEventListener("click", () => {
    assetPicker({
      context: { kind: "stateField", stateId: state.id, field: "firstAsset" },
      category: "layer1",
      selected: state.firstAsset,
      title: "选择第一层 Lv1 基础地",
    });
  }));
  $$('[data-pick-land]').forEach((button) => button.addEventListener("click", () => {
    const type = state.landTypes.find((t) => t.id === button.dataset.pickLand);
    if (!type) return;
    const level = type.levels[Number(button.dataset.levelIndex)];
    assetPicker({
      context: { kind: "landLevel", stateId: state.id, typeId: type.id, levelIndex: Number(button.dataset.levelIndex) },
      category: "land",
      selected: level?.asset,
      title: `选择 ${type.name} Lv.${level?.level} 素材`,
    });
  }));
  $$('[data-remove-land-type]').forEach((button) => button.addEventListener("click", () => {
    if (state.landTypes.length <= 1) return;
    state.landTypes = state.landTypes.filter((t) => t.id !== button.dataset.removeLandType);
    renderStateEditor(); markDirty();
  }));
  $$('[data-land-name]').forEach((input) => input.addEventListener("change", () => {
    const type = state.landTypes.find((t) => t.id === input.dataset.landName);
    if (type) type.name = input.value.trim() || type.name;
    markDirty();
  }));
  $$('[data-land-resource]').forEach((select) => select.addEventListener("change", () => {
    const type = state.landTypes.find((t) => t.id === select.dataset.landResource);
    if (type) {
      type.resource = Number(select.value);
      for (const level of type.levels || []) {
        if (Number(level.level) === 1) {
          level.asset = null;
          level.assetOverride = false;
        } else if (level.assetOverride !== true) {
          level.asset = resourceAssetId(project, type.resource, level.level);
        }
      }
      renderStateEditor();
    }
    markDirty();
  }));
  $$('[data-add-land-level]').forEach((button) => button.addEventListener("click", () => {
    const type = state.landTypes.find((t) => t.id === button.dataset.addLandLevel);
    const select = $(`[data-new-level="${CSS.escape(type.id)}"]`);
    if (!type || !select?.value) return;
    const level = Number(select.value);
    if (type.levels.some((l) => l.level === level)) return;
    const nearest = [...type.levels].sort((a, b) => Math.abs(a.level - level) - Math.abs(b.level - level))[0];
    type.levels.push({
      level,
      asset: resourceAssetId(project, type.resource, level),
      assetOverride: false,
    });
    type.levels.sort((a, b) => a.level - b.level);
    renderStateEditor(); markDirty();
  }));
  $$('[data-land-level-number]').forEach((select) => select.addEventListener("change", () => {
    const type = state.landTypes.find((t) => t.id === select.dataset.landLevelNumber);
    if (!type) return;
    const index = Number(select.dataset.levelIndex);
    const level = Number(select.value);
    if (type.levels.some((l, i) => i !== index && Number(l.level) === level)) {
      toast(`Lv.${level} 已存在`, "error");
      renderStateEditor();
      return;
    }
    type.levels[index].level = level;
    if (level === 1) {
      type.levels[index].asset = null;
      type.levels[index].assetOverride = false;
    } else if (type.levels[index].assetOverride !== true) {
      type.levels[index].asset = resourceAssetId(project, type.resource, level);
    }
    type.levels.sort((a, b) => a.level - b.level);
    renderStateEditor();
    markDirty();
  }));
  $$('[data-reset-land-asset]').forEach((button) => button.addEventListener("click", () => {
    const type = state.landTypes.find((t) => t.id === button.dataset.resetLandAsset);
    const level = type?.levels[Number(button.dataset.levelIndex)];
    if (!type || !level) return;
    level.assetOverride = false;
    level.asset = resourceAssetId(project, type.resource, level.level);
    renderStateEditor();
    syncResourceAssetsToResult();
    markDirty("已恢复跟随全局资源库");
  }));
  $$('[data-remove-land-level]').forEach((button) => button.addEventListener("click", () => {
    const type = state.landTypes.find((t) => t.id === button.dataset.removeLandLevel);
    if (!type || type.levels.length <= 1) return;
    type.levels.splice(Number(button.dataset.levelIndex), 1);
    renderStateEditor(); markDirty();
  }));
}

function selectState(id, options = {}) {
  if (!project.states.some((s) => s.id === id)) return;
  selectedStateId = id;
  if (options.preserveCell) selectedStateIds.add(id);
  else selectedStateIds = new Set([id]);
  preview?.setSelectedState?.(id);
  preview?.setSelectedStates?.([...selectedStateIds]);
  if (!options.preserveCell) {
    pickedCell = null;
    preview.setSelectedCell(null);
    renderLayers();
    renderResourceBindings();
  }
  renderStateOptions();
  renderStateEditor();
  if (!options.preserveCell) {
    $(".right-panel .panel-scroll").scrollTop = 0;
  }
  const state = currentState();
  if (state) {
    $("#status-message").textContent = `${state.name} · 城池 ${state.cityCount} · 关卡 ${state.passCount} · ${state.landTypes.length} 类土地`;
    // 选中州不自动移动相机，避免打断浏览。
  }
}

function updateOrientationPanel() {
  const info = $("#picked-cell-info");
  if (info) {
    info.innerHTML = pickedCell
      ? `<b>x ${pickedCell.x} · y ${pickedCell.y}</b><span>wid ${pickedCell.wid} · ${esc(pickedCell.state?.name || pickedCell.stateId)}</span><span>${pickedCell.layerId || "—"} 州层 · ${pickedCell.level === 1 ? "一级基础地" : `四级 · ${esc(pickedCell.landName || "土地")} · ${RESOURCE_TYPES[pickedCell.resource] || "资源"} Lv.${pickedCell.level}`}</span><small>${esc(assetById(pickedCell.assetId)?.name || pickedCell.assetId || "默认素材")}</small>`
      : "尚未点击地块。点击地图后自动定位州、层级、资源、等级和素材。";
  }
  const quickCoordinate = $("#quick-cell-coordinate");
  if (quickCoordinate) quickCoordinate.textContent = pickedCell ? `x ${pickedCell.x} · y ${pickedCell.y}` : "点击地图选格后可用";
  $("#cell-quickbar")?.classList.toggle("has-selection", Boolean(pickedCell));
  $$('[data-quick-transform]').forEach((button) => { button.disabled = !pickedCell; });
  $$('[data-orientation-scope]').forEach((b) => b.classList.toggle("active", b.dataset.orientationScope === orientationScope));
  $$('[data-orientation-layer]').forEach((b) => b.classList.toggle("active", b.dataset.orientationLayer === orientationLayer));
  const stats = cellTransformStats(project);
  const count = $("#orientation-op-count");
  if (count) count.textContent = stats.operations ? `${stats.operations} 次记录` : "未调整";
  const range = $("#orientation-range");
  if (range) {
    range.textContent = orientationScope === "cell"
      ? pickedCell ? `范围：当前格 ${pickedCell.x},${pickedCell.y}` : "范围：未选择当前格"
      : orientationScope === "region"
        ? regionRect ? `范围：X ${regionRect.x0}–${regionRect.x1} · Y ${regionRect.y0}–${regionRect.y1}` : "范围：请在地图拖框"
        : `范围：已选 ${targetStates().length} 州（按州域裁剪）`;
  }
  const tool = $("#region-select-tool");
  if (tool) {
    tool.classList.toggle("active", mapTool === "region");
    tool.setAttribute("aria-pressed", String(mapTool === "region"));
  }
}

function locatePickedCell(picked) {
  if (!picked?.state) return;
  pickedCell = picked;
  // 先更新不随州编辑器重建的固定底栏，再执行较重的属性面板渲染。
  updateOrientationPanel();
  if (selectedStateId !== picked.stateId) {
    selectedStateId = picked.stateId;
    selectedStateIds.add(picked.stateId);
    preview.setSelectedStates([...selectedStateIds]);
    renderStateOptions();
  }
  renderStateEditor();
  renderLayers();
  renderResourceBindings();
  updateOrientationPanel();
  requestAnimationFrame(() => {
    const state = project.states.find((s) => s.id === picked.stateId);
    const type = state?.landTypes?.find((t) => t.id === picked.typeId) || state?.landTypes?.[picked.typeIndex];
    let targetLevel = Number(picked.level);
    if (targetLevel > 1 && type && !type.levels.some((l) => Number(l.level) === targetLevel)) {
      targetLevel = type.levels
        .filter((l) => Number(l.level) >= 2)
        .sort((a, b) => Math.abs(Number(a.level) - picked.level) - Math.abs(Number(b.level) - picked.level))[0]?.level || targetLevel;
    }
    const panel = $(".right-panel .panel-scroll");
    const target = picked.level === 1 ? $("#layer-base-field") : $(`#land-row-${CSS.escape(picked.typeId)}-${targetLevel}`);
    if (target && panel) {
      const top = target.getBoundingClientRect().top - panel.getBoundingClientRect().top + panel.scrollTop - 110;
      panel.scrollTop = Math.max(0, top);
      // 图片/字体布局完成后再校正一次，避免首次计算因懒加载高度变化而偏离。
      requestAnimationFrame(() => {
        if (!target.isConnected) return;
        const corrected = target.getBoundingClientRect().top - panel.getBoundingClientRect().top + panel.scrollTop - 110;
        panel.scrollTop = Math.max(0, corrected);
      });
    }
    const boundNote = targetLevel !== Number(picked.level) ? `，该等级未单独配置，使用最近的 Lv.${targetLevel} 绑定` : "";
    $("#status-message").textContent = `已定位 ${picked.state.name} · ${picked.layerId} 州层 · ${picked.level === 1 ? "一级底图" : `${picked.landName} / ${RESOURCE_TYPES[picked.resource]} Lv.${picked.level}`} · ${assetById(picked.assetId)?.name || "默认素材"}${boundNote}`;
  });
}

function orientationTargetRect() {
  if (orientationScope === "cell") {
    if (!pickedCell) {
      toast("请先在地图上点击一个地块", "error");
      return null;
    }
    return { rect: { x0: pickedCell.x, y0: pickedCell.y, x1: pickedCell.x, y1: pickedCell.y }, stateIds: null };
  }
  if (orientationScope === "region") {
    if (!regionRect) {
      toast("请先点击“框选地块”，再在地图上拖出矩形区域", "error");
      return null;
    }
    return { rect: regionRect, stateIds: null };
  }
  return {
    rect: { x0: 0, y0: 0, x1: 1249, y1: 1249 },
    stateIds: targetStates().map((s) => s.id),
  };
}

function applyOrientationAction(action, quickCell = false) {
  if (quickCell && !pickedCell) return toast("请先在地图上点击一个地块", "error");
  const previousScope = orientationScope;
  if (quickCell) orientationScope = "cell";
  const target = orientationTargetRect();
  if (quickCell) orientationScope = previousScope;
  if (!target) return;
  const layers = quickCell || orientationLayer === "all" ? ["base", "detail", "resource"] : [orientationLayer];
  const entry = createCellTransform(project, action, target.rect, {
    stateIds: target.stateIds,
    layers,
    worldSize: project.worldSize || 1250,
  });
  appendCellTransform(project, entry);
  preview.setCellTransforms(project.cellTransforms);
  preview.setSelectedCell(pickedCell);
  markDirty("方向调整只影响素材外观，已直接应用到当前地图并可导出");
  updateOrientationPanel();
  const label = { "rotate-cw": "顺时针 90°", "rotate-ccw": "逆时针 90°", "flip-x": "左右翻转", "flip-y": "上下翻转", reset: "还原" }[action];
  toast(`${label}：${quickCell || orientationScope === "cell" ? `当前格 ${pickedCell.x},${pickedCell.y}` : orientationScope === "region" ? "框选区域" : `所选 ${target.stateIds.length} 州`}`, "success", 2400);
}

function bindOrientationControls() {
  updateOrientationPanel();
  $$('[data-quick-transform]').forEach((button) => {
    // 快捷栏在州编辑器之外、不会随 renderStateEditor 重建；onclick 避免重复绑定。
    button.onclick = () => applyOrientationAction(button.dataset.quickTransform, true);
  });
  $$('[data-orientation-scope]').forEach((button) => button.addEventListener("click", () => {
    orientationScope = button.dataset.orientationScope;
    mapTool = orientationScope === "region" ? "region" : "pan";
    preview.setToolMode(mapTool);
    updateOrientationPanel();
  }));
  $$('[data-orientation-layer]').forEach((button) => button.addEventListener("click", () => {
    orientationLayer = button.dataset.orientationLayer;
    updateOrientationPanel();
  }));
  $$('[data-transform]').forEach((button) => button.addEventListener("click", () => applyOrientationAction(button.dataset.transform)));
  $("#undo-cell-transform")?.addEventListener("click", () => {
    const ops = project.cellTransforms?.operations || [];
    if (!ops.length) return toast("没有可撤销的方向操作", "info");
    ops.pop();
    preview.setCellTransforms(project.cellTransforms);
    markDirty("已撤销上一次方向调整");
    updateOrientationPanel();
  });
  $("#clear-cell-transforms")?.addEventListener("click", () => {
    if (!(project.cellTransforms?.operations || []).length) return toast("当前没有方向调整", "info");
    project.cellTransforms.operations = [];
    preview.setCellTransforms(project.cellTransforms);
    markDirty("已清空全部方向调整，恢复默认正向素材");
    updateOrientationPanel();
  });
}

function updateCoordinate(picked) {
  const node = $("#map-coordinate");
  if (!picked) {
    node.textContent = "x — · y — · wid —";
    return;
  }
  if (picked.kind === "city" || picked.kind === "gate") {
    const c = picked.item;
    const passage = c.passageKind === "mountainPass" ? " · 山口" : c.passageKind === "riverCrossing" ? " · 渡口" : "";
    node.textContent = `x ${c.x} · y ${c.y} · wid ${c.wid} · ${c.name}${passage}`;
  } else {
    const featureNames = ["", "道路", "河流", "山体", "城区", "关隘"];
    const resource = picked.resource ? ` · ${RESOURCE_TYPES[picked.resource] || "资源地"} Lv.${picked.level}` : "";
    node.textContent = `x ${picked.x} · y ${picked.y} · wid ${picked.wid}${picked.state ? ` · ${picked.state.name}` : " · 海外"}${resource}${picked.feature ? ` · ${featureNames[picked.feature] || ""}` : ""}`;
  }
}

async function generate({ notify = true } = {}) {
  if (pendingRender) return pendingRender;
  const validation = validateProject(project);
  if (validation.errors.length) {
    toast(validation.errors[0], "error", 5000);
    return null;
  }
  $("#map-loading").classList.remove("hidden");
  $("#generate").disabled = true;
  pendingRender = new Promise((resolve) => setTimeout(resolve, 40));
  await pendingRender;
  try {
    generated = generateMap(project);
    generatedStructureKey = structureKey(project);
    preview.setData(generated, allAssets());
    preview.setCellTransforms(project.cellTransforms);
    preview.setSelectedCell(pickedCell);
    preview.setSelectedState(selectedStateId);
    renderLayers();
    renderResourceBindings();
    renderStateEditor();
    const s = generated.stats;
    $("#summary-name").textContent = project.name;
    $("#summary-stats").textContent = `${s.states} 州 · ${s.cities} 城 · ${s.gates} 关 · ${s.resourceNodes} 资源点 · ${s.roads} 路`;
    $("#status-message").textContent = `生成完成：${s.stateCells.toLocaleString()} 个州域格，${s.waterCells.toLocaleString()} 水域格，${s.mountainCells.toLocaleString()} 山体格。`;
    $("#generate-hint").textContent = "已生成；修改配置后可再次重建";
    $("#generate").classList.remove("has-changes");
    dirty = false;
    if (notify) toast(`已生成：${s.states} 州 / ${s.cities} 城 / ${s.gates} 关 / ${s.resourceNodes} 资源点 / ${s.roads} 条道路`, "success", 4200);
    return generated;
  } catch (error) {
    console.error(error);
    toast(`生成失败：${error.message}`, "error", 6000);
    return null;
  } finally {
    pendingRender = null;
    $("#generate").disabled = false;
    $("#map-loading").classList.add("hidden");
  }
}

function downloadJson() {
  if (!generated || hasStructuralChanges()) {
    toast(!generated ? "请先生成地图" : "地块结构、等级或州参数已修改，请先点击「生成地图」再导出", "error");
    return;
  }
  try {
    const data = buildExport(project, generated, {
      assets: allAssets(),
      embedImages: $("#embed-assets").checked,
      includeTerrain: $("#export-terrain").checked,
    });
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json;charset=utf-8" });
    downloadBlob(blob, `${safeFilename(project.name)}.world.json`);
    showExportInfo(data, blob.size);
    toast("JSON 已导出，包含州、城、关、路、建议表行与地形中间串", "success", 4500);
  } catch (error) {
    console.error(error);
    toast(`导出失败：${error.message}`, "error");
  }
}

function showExportInfo(data, bytes) {
  $("#export-dialog-body").innerHTML = `
    <h3>已导出的内容</h3>
    <ul>
      <li>地图工程与全部州配置，schema <code>${data.schema}</code>。</li>
      <li>${data.cities.length} 座城、${data.gates.length} 座关、${data.roads.length} 条道路及坐标。</li>
      <li><code>suggestedRows.world_city</code> / <code>region</code> / <code>world_anchor</code> 建议表行。</li>
      <li>${data.terrain ? "三份 1,565,001 字符的地形 ASCII 中间串。" : "未包含地形串（导出前已关闭）。"}</li>
      <li>${data.assets.length} 个被使用的素材${$("#embed-assets").checked ? "，自定义上传图以 Data URL 内嵌" : "，仅保留 ID/来源清单"}；v52 默认图保留工具内相对路径和锚点元数据。文件约 ${(bytes / 1024 / 1024).toFixed(2)} MB。</li>
    </ul>
    <h3>与 f2 项目的边界</h3>
    <p class="warning">这是可转换的新地图中间格式，不是已验证可直接覆盖运行的服务端存档。请勿直接替换 <code>terrain_all.bin</code>、<code>terrain_deco.bin</code>、<code>terrain_resource.txt</code> 或现有区服数据。</p>
    <h3>坐标与转换</h3>
    <p>Godot 坐标为 <code>0..1249</code>，<code>wid=x*10000+y</code>；服务端地形使用 <code>(x-1)*1251+(y-1)</code>。导出的地形串已按 x+1/y+1 写入。导入现有客户端还需同步 region、world_anchor、world_city、语言表及归属/运行期存档。</p>`;
  $("#export-dialog").showModal();
}

async function downloadPng(currentOnly = false) {
  if (!generated) {
    toast("请先生成地图", "error");
    return;
  }
  if (dirty) toast("当前导出的是上一次生成结果；如需包含最新修改，请重新生成", "info", 4200);
  try {
    $("#map-loading").classList.remove("hidden");
    const blob = currentOnly ? await preview.exportCurrentPng() : await preview.exportPng();
    downloadBlob(blob, `${safeFilename(project.name)}${currentOnly ? ".view" : ""}.png`);
    toast(currentOnly ? "当前视图 PNG 已导出" : "2400×1600 PNG 已导出", "success");
  } catch (error) {
    toast(`PNG 导出失败：${error.message}`, "error");
  } finally {
    $("#map-loading").classList.add("hidden");
  }
}

function renderAssetCategories() {
  const counts = (category) => assetsInCategory([...uploadAssets, ...v52Assets], category).length;
  $("#asset-categories").innerHTML = `
    <button class="asset-category ${assetDialogCategory === "all" ? "active" : ""}" data-asset-category="all"><span>全部素材</span><span class="cat-count">${allAssets().length}</span></button>
    ${ASSET_CATEGORIES.map((c) => `<button class="asset-category ${assetDialogCategory === c.id ? "active" : ""}" data-asset-category="${c.id}"><span>${esc(c.name.split(" · ")[0])}</span><span class="cat-count">${counts(c.id) + assetsInCategory(BUILTIN_ASSETS, c.id).length}</span></button>`).join("")}`;
  $$('[data-asset-category]').forEach((button) => button.addEventListener("click", () => {
    assetDialogCategory = button.dataset.assetCategory;
    renderAssetDialog();
  }));
}

function assetCard(asset) {
  const selected = pickerSelection.includes(asset.id);
  return `<article class="asset-card ${selected ? "selected" : ""}" data-asset-id="${esc(asset.id)}">
    <div class="asset-card-preview ${asset.id?.startsWith("v52:") ? "has-alpha" : ""}" data-asset-select="${esc(asset.id)}">
      <input class="asset-card-check" type="checkbox" ${selected ? "checked" : ""} tabindex="-1">
      ${asset.dataUrl ? `<img src="${esc(asset.dataUrl)}" alt="${esc(asset.name)}" loading="lazy">` : `<div class="builtin-art" style="background:linear-gradient(145deg,${asset.colors?.[0]},${asset.colors?.[1]});display:grid;place-items:center;color:rgba(255,255,255,.72);font-size:10px">${esc(asset.name)}</div>`}
    </div>
    <div class="asset-card-name" title="${esc(asset.name)}">${esc(asset.name)}</div>
    <div class="asset-card-meta">${asset.width ? `${asset.width}×${asset.height}` : "内置示例"} · ${asset.resType ? `res_type ${asset.resType} · Lv${asset.level}${asset.mixed ? " · 混合产出" : ""}` : asset.category === "land" && asset.resource ? `资源 ${asset.resource}` : esc(categoryName(asset.category).split(" · ")[0])}</div>
    <div class="asset-card-actions">
      <button data-asset-rename="${esc(asset.id)}" ${asset.id.startsWith("builtin:") || asset.id.startsWith("v52:") ? "disabled" : ""}>重命名</button>
      <button data-asset-move="${esc(asset.id)}" ${asset.id.startsWith("builtin:") || asset.id.startsWith("v52:") ? "disabled" : ""}>移动</button>
      <button class="danger" data-asset-delete="${esc(asset.id)}" ${asset.id.startsWith("builtin:") || asset.id.startsWith("v52:") ? "disabled" : ""}>删除</button>
    </div>
  </article>`;
}

function renderAssetGrid() {
  const category = assetDialogCategory;
  let assets = category === "all" ? allAssets() : assetsInCategory(allAssets(), category);
  $("#asset-grid").innerHTML = assets.length ? assets.map(assetCard).join("") : `<div class="asset-empty">这个分类还没有素材。<br>点击上方区域批量上传 PNG、JPG、WebP 或 SVG。</div>`;
  $("#asset-grid-title").textContent = assetDialogMode === "pick" ? pickerContext?.title : category === "all" ? "全部素材" : categoryName(category);
  $("#asset-selection-hint").textContent = assetDialogMode === "pick" ? (pickerContext?.multiple ? "可点选多张" : "点选一张") : `${assets.length} 项`;
  $("#picker-selected-count").textContent = pickerSelection.length ? `已选择 ${pickerSelection.length} 个素材` : "未选择";

  $$('[data-asset-select]').forEach((previewNode) => previewNode.addEventListener("click", () => {
    const id = previewNode.dataset.assetSelect;
    if (assetDialogMode !== "pick") return;
    if (pickerContext.multiple) {
      pickerSelection = pickerSelection.includes(id) ? pickerSelection.filter((v) => v !== id) : [...pickerSelection, id];
    } else {
      pickerSelection = [id];
    }
    renderAssetGrid();
  }));
  $$('[data-asset-rename]').forEach((button) => button.addEventListener("click", async () => {
    const asset = uploadAssets.find((a) => a.id === button.dataset.assetRename);
    if (!asset) return;
    const name = prompt("素材名称", asset.name);
    if (!name?.trim()) return;
    asset.name = name.trim();
    await putAsset(asset);
    renderAssetGrid();
    renderCityLevels();
    renderStateEditor();
    renderRoadPicker();
    markDirty();
  }));
  $$('[data-asset-move]').forEach((button) => button.addEventListener("click", async () => {
    const asset = uploadAssets.find((a) => a.id === button.dataset.assetMove);
    if (!asset) return;
    const options = ASSET_CATEGORIES.map((c, i) => `${i + 1}. ${c.name}`).join("\n");
    const answer = prompt(`移动到分类（输入序号）：\n${options}`, String(ASSET_CATEGORIES.findIndex((c) => c.id === asset.category) + 1));
    const index = Number(answer) - 1;
    if (!ASSET_CATEGORIES[index]) return;
    asset.category = ASSET_CATEGORIES[index].id;
    await putAsset(asset);
    renderAssetDialog();
    renderCityLevels();
    toast("素材分类已移动；已引用它的州配置不变", "success");
  }));
  $$('[data-asset-delete]').forEach((button) => button.addEventListener("click", async () => {
    const asset = uploadAssets.find((a) => a.id === button.dataset.assetDelete);
    if (!asset) return;
    const used = JSON.stringify(project).includes(asset.id);
    if (!confirm(`删除「${asset.name}」？${used ? "\n当前工程有配置正在引用它，删除后会回退为程序绘制。" : ""}`)) return;
    await dbDeleteAsset(asset.id);
    uploadAssets = uploadAssets.filter((a) => a.id !== asset.id);
    pickerSelection = pickerSelection.filter((id) => id !== asset.id);
    renderAssetDialog();
    renderCityLevels();
    renderStateEditor();
    renderRoadPicker();
    markDirty();
    toast("素材已从本机素材库删除");
  }));
}

function renderAssetDialog() {
  $("#asset-count").textContent = uploadAssets.length;
  renderAssetCategories();
  renderAssetGrid();
  const pickerFooter = $("#asset-picker-footer");
  pickerFooter.classList.toggle("hidden", assetDialogMode !== "pick");
  $("#asset-dialog-title").textContent = assetDialogMode === "pick" ? "选择地图素材" : "素材库";
  $("#asset-dialog-subtitle").textContent = assetDialogMode === "pick"
    ? `${categoryName(pickerContext?.category)} · 可上传新图后直接选择`
    : "上传素材保存在当前浏览器 IndexedDB；v52 默认图随工具提供，不可改名、移动或删除。";
}

function openAssetLibrary(category = "all") {
  assetDialogMode = "manage";
  assetDialogCategory = category;
  pickerContext = null;
  pickerSelection = [];
  renderAssetDialog();
  $("#asset-dialog").showModal();
}

async function handleFiles(fileList) {
  const files = [...fileList].filter((f) => f.type.startsWith("image/") || /\.(png|jpe?g|webp|gif|svg)$/i.test(f.name));
  if (!files.length) {
    toast("请选择图片文件", "error");
    return;
  }
  const uploadCategory = assetDialogCategory === "border" ? "mountain" : assetDialogCategory;
  const defaultCategory = uploadCategory === "all" ? (pickerContext?.category === "border" ? "mountain" : pickerContext?.category || "layer1") : uploadCategory;
  let success = 0;
  for (const file of files) {
    if (file.size > 12 * 1024 * 1024) {
      toast(`「${file.name}」超过 12 MB，已跳过`, "error", 4500);
      continue;
    }
    try {
      const dataUrl = await readFileAsDataUrl(file);
      const image = new Image();
      image.src = dataUrl;
      await image.decode().catch(() => null);
      const asset = {
        id: `upload:${crypto.randomUUID ? crypto.randomUUID() : `${Date.now()}-${Math.random()}`}`,
        name: file.name.replace(/\.[^.]+$/, ""),
        category: defaultCategory,
        dataUrl,
        width: image.naturalWidth || null,
        height: image.naturalHeight || null,
        mime: file.type,
        size: file.size,
        createdAt: Date.now(),
      };
      await putAsset(asset);
      uploadAssets.push(asset);
      if (assetDialogMode === "pick") {
        if (pickerContext?.multiple) pickerSelection.push(asset.id);
        else pickerSelection = [asset.id];
      }
      success++;
    } catch (error) {
      console.error(error);
      toast(`上传「${file.name}」失败`, "error");
    }
  }
  $("#asset-files").value = "";
  renderAssetDialog();
  renderCityLevels();
  toast(`已导入 ${success} 张素材到「${categoryName(defaultCategory)}」`, "success");
}

function confirmPicker() {
  if (!pickerSelection.length) {
    toast("请至少选择一个素材", "error");
    return;
  }
  const context = pickerContext;
  const state = project.states.find((s) => s.id === context?.stateId);
  if (context?.kind === "road") {
    project.roadAsset = pickerSelection[0];
    renderRoadPicker();
  } else if (state && context?.kind === "stateField") {
    const targets = ["firstAsset", "secondAssets", "borderAssets"].includes(context.field) ? targetStates() : [state];
    for (const target of targets) target[context.field] = pickerSelection[0];
    toast(`${pickerSelection.length ? "素材已应用" : "已更新"}到 ${targets.length} 个选中州`, "success");
  } else if (state && context?.kind === "stateMulti") {
    for (const target of targetStates()) {
      if (context.field === "borderAssets" && context.borderKind === "mountain") {
        // 专用“上传并替换山图”入口：移除旧山体、保留河流，保证该州山脉链统一使用新图。
        const kept = (target.borderAssets || []).filter((id) => classifyBorderAsset(id, allAssets()) !== "mountain");
        target.borderAssets = [...new Set([...kept, ...pickerSelection])];
        target.borderKind = "mountain";
      } else {
        target[context.field] = [...new Set([...(target[context.field] || []), ...pickerSelection])];
        if (context.field === "borderAssets" && pickerSelection.length) {
          const selectedKinds = new Set(pickerSelection.map((id) => classifyBorderAsset(id, allAssets())));
          // 普通多选只在本次素材类型单一时自动切换；混合选择保持用户当前类型。
          if (selectedKinds.size === 1) target.borderKind = [...selectedKinds][0];
        }
      }
      if (context.field === "borderAssets" && pickerSelection.length) target.borderEnabled = true;
    }
    toast(`${context.borderKind === "mountain" ? "已替换山体素材" : "已添加素材"}，应用到 ${targetStates().length} 个选中州`, "success");
  } else if (context?.kind === "resourceLevel") {
    setResourceAssetBinding(project, context.resource, context.level, pickerSelection[0]);
    renderResourceBindings();
  } else if (context?.kind === "resourceAll") {
    for (let level = 2; level <= 9; level++) setResourceAssetBinding(project, context.resource, level, pickerSelection[0]);
    renderResourceBindings();
  } else if (state && context?.kind === "landLevel") {
    let applied = 0;
    for (const target of targetStates()) {
      const type = target.landTypes.find((t) => t.id === context.typeId)
        || target.landTypes.find((t) => t.resource === state.landTypes.find((x) => x.id === context.typeId)?.resource);
      const sourceLevel = state.landTypes.find((t) => t.id === context.typeId)?.levels[context.levelIndex];
      const level = type?.levels.find((l) => Number(l.level) === Number(sourceLevel?.level));
      if (level && Number(level.level) > 1) {
        level.asset = pickerSelection[0];
        level.assetOverride = true;
        applied++;
      }
    }
    toast(`四级资源图已覆盖 ${applied} 个选中州的同等级地块`, "success");
  }
  $("#asset-dialog").close();
  renderStateEditor();
  renderRoadPicker();
  syncResourceAssetsToResult();
  markDirty("素材绑定已更新，现有预览已刷新");
}

async function importProjectFile(file) {
  try {
    const data = JSON.parse(await file.text());
    const imported = data.project || data;
    if (!imported || typeof imported !== "object" || !Array.isArray(imported.layers) || !Array.isArray(imported.states)) {
      throw new Error("不是有效的地图工程 JSON");
    }
    if (data.schema && data.schema !== MAP_SCHEMA) throw new Error(`不支持的 schema：${data.schema}`);
    $("#import-dialog").close();
    project = imported;
    pickedCell = null;
    regionRect = null;
    orientationScope = "cell";
    mapTool = "pan";
    preview.setToolMode("pan");
    project.layerCount = [3, 4].includes(Number(project.layerCount)) ? Number(project.layerCount) : project.layers.length;
    project.worldSize = 1250;
    project.cityLevels = Array.isArray(project.cityLevels) && project.cityLevels.length === 10 ? project.cityLevels : createDefaultProject().cityLevels;
    migrateResourceBindings(project);
    syncStates(project);
    selectOnlyState(project.states.find((s) => s.enabled !== false)?.id || project.states[0]?.id);

    // v52 默认图从工具静态库加载；只合并工程中保存的锚点等元数据。
    for (const asset of data.assets || []) {
      if (!asset.id?.startsWith("v52:")) continue;
      const index = v52Assets.findIndex((a) => a.id === asset.id);
      if (index >= 0) v52Assets[index] = { ...v52Assets[index], ...asset, dataUrl: v52Assets[index].dataUrl };
    }
    // 导出时内嵌的自定义图片仅作为工程素材恢复，不重复写入已有 ID。
    let restored = 0;
    for (const asset of data.assets || []) {
      if (!asset.id?.startsWith("upload:") || !asset.dataUrl || uploadAssets.some((a) => a.id === asset.id)) continue;
      await putAsset(asset);
      uploadAssets.push(asset);
      restored++;
    }
    renderAll();
    markDirty("工程已导入，点击「生成地图」查看");
    await generate();
    toast(`工程导入成功${restored ? `，恢复 ${restored} 张内嵌素材` : ""}`, "success");
  } catch (error) {
    console.error(error);
    toast(`导入失败：${error.message}`, "error", 5000);
  }
}

function renderAll() {
  renderTop();
  renderLayers();
  renderResourceBindings();
  renderCityLevels();
  renderStateOptions();
  renderStateEditor();
}

function bindGlobal() {
  $("#project-name").addEventListener("change", (e) => { project.name = e.target.value.trim() || "未命名世界"; markDirty(); });
  $("#seed").addEventListener("change", (e) => { project.seed = Number(e.target.value) || 0; markDirty(); });
  $$("#layer-count-segment button").forEach((button) => button.addEventListener("click", () => {
    const count = Number(button.dataset.layers);
    if (count === project.layerCount) return;
    if (/^星尘 · [34] 层州新世界$/.test(project.name || "")) project.name = `星尘 · ${count} 层州新世界`;
    setLayerCount(project, count);
    selectOnlyState(project.states.find((s) => s.enabled)?.id || project.states[0]?.id);
    renderAll();
    markDirty("层数已切换，点击「生成地图」重建");
  }));
  $("#auto-roads").addEventListener("change", (e) => { project.autoRoads = e.target.checked; markDirty(); });
  $$("#boundary-style-segment button").forEach((button) => button.addEventListener("click", () => {
    project.boundaryStyle = button.dataset.boundary;
    renderTop();
    markDirty("边界形态已切换，点击「生成地图」对比");
  }));
  $("#boundary-roughness").addEventListener("input", (e) => {
    project.boundaryRoughness = Number(e.target.value);
    $("#boundary-roughness-value").textContent = `${project.boundaryRoughness}%`;
    markDirty();
  });
  $("#inner-irregularity").addEventListener("input", (e) => {
    project.innerIrregularity = Number(e.target.value);
    $("#inner-irregularity-value").textContent = `${project.innerIrregularity}%`;
    markDirty();
  });
  $("#boundary-affinity").addEventListener("input", (e) => {
    project.boundaryAffinity = Number(e.target.value);
    $("#boundary-affinity-value").textContent = `${project.boundaryAffinity}%`;
    markDirty();
  });
  $("#resource-density").addEventListener("input", (e) => {
    project.resourceNodeDensity = Number(e.target.value);
    $("#resource-density-value").textContent = `${project.resourceNodeDensity}%`;
    markDirty();
  });
  $("#export-terrain").addEventListener("change", (e) => { project.exportTerrainStrings = e.target.checked; markDirty(); });
  $("#embed-assets").addEventListener("change", (e) => {
    project.embedAssets = e.target.checked;
    saveProject(project);
  });
  $("#road-width").addEventListener("change", (e) => { project.roadWidth = Number(e.target.value); markDirty(); });
  $("#road-asset-picker").addEventListener("click", () => {
    assetPicker({ context: { kind: "road" }, category: "road", selected: project.roadAsset, title: "选择道路素材" });
  });
  $("#generate").addEventListener("click", () => generate());
  $("#export-json").addEventListener("click", downloadJson);
  $("#export-png").addEventListener("click", () => downloadPng(false));
  $("#current-png").addEventListener("click", () => downloadPng(true));
  $("#fit-map").addEventListener("click", () => {
    const wasResourceFocus = preview.resourceFocus;
    preview.fit();
    if (wasResourceFocus) {
      for (const [selector, key] of [["#show-labels", "labels"], ["#show-roads", "roads"], ["#show-cities", "cities"], ["#show-barriers", "barriers"]]) {
        $(selector).checked = true;
        preview.setShow(key, true);
      }
    }
  });
  $("#region-select-tool").addEventListener("click", () => {
    mapTool = mapTool === "region" ? "pan" : "region";
    orientationScope = mapTool === "region" ? "region" : "cell";
    preview.setToolMode(mapTool);
    updateOrientationPanel();
    if (mapTool === "region") toast("在地图上按住左键拖出矩形；松开后可对该范围旋转或翻转", "info", 3200);
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && mapTool === "region" && !$("dialog[open]")) {
      mapTool = "pan";
      orientationScope = "cell";
      preview.setToolMode("pan");
      updateOrientationPanel();
    }
  });
  $("#focus-resource").addEventListener("click", () => {
    if (!generated) return toast("请先生成地图", "error");
    const focused = preview.focusStateResources(selectedStateId);
    if (focused) {
      for (const [selector, key] of [["#show-labels", "labels"], ["#show-roads", "roads"], ["#show-cities", "cities"]]) {
        $(selector).checked = false;
        preview.setShow(key, false);
      }
      $("#show-barriers").checked = true;
      preview.setShow("barriers", true);
      $("#show-textures").checked = true;
      toast("已放大当前州：一级底图、二级杂色、三级州界山河与四级资源按顺序显示；右上角 ▣ 导出当前视图", "info", 4200);
    }
  });
  $("#zoom-in").addEventListener("click", () => preview.zoomAt(1.25));
  $("#zoom-out").addEventListener("click", () => preview.zoomAt(1 / 1.25));
  $$("#view-segment button").forEach((button) => button.addEventListener("click", () => {
    $$("#view-segment button").forEach((b) => b.classList.toggle("active", b === button));
    preview.setMode(button.dataset.view);
  }));
  const showMap = (id, key) => $(id).addEventListener("change", (e) => preview.setShow(key, e.target.checked));
  showMap("#show-labels", "labels");
  showMap("#show-roads", "roads");
  showMap("#show-barriers", "barriers");
  showMap("#show-cities", "cities");
  showMap("#show-textures", "textures");
  $("#show-diamond-borders").addEventListener("change", (e) => {
    project.showDiamondBorders = e.target.checked;
    preview.setShow("diamondBorders", e.target.checked);
    saveProject(project);
    toast(e.target.checked ? "已显示州界轮廓；地块网格由“地块网格”单独控制" : "已隐藏州界轮廓；每格网格和三级山河不受影响", "info", 2600);
  });
  $("#show-cell-grid").addEventListener("change", (e) => {
    project.showCellGrid = e.target.checked;
    preview.setShow("cellGrid", e.target.checked);
    saveProject(project);
    toast(e.target.checked ? "已显示每块菱形地边线与参考网格" : "已隐藏每块菱形地边线与参考网格；州界、三级山河和资源保留", "info", 2600);
  });

  $("#state-select").addEventListener("change", (e) => selectState(e.target.value));
  $("#prev-state").addEventListener("click", () => stepState(-1));
  $("#next-state").addEventListener("click", () => stepState(1));
  $("#open-assets").addEventListener("click", () => openAssetLibrary());
  $("#asset-dropzone").addEventListener("click", (e) => {
    if (e.target.tagName !== "INPUT") $("#asset-files").click();
  });
  $("#asset-dropzone").addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === " ") $("#asset-files").click();
  });
  $("#asset-files").addEventListener("change", (e) => handleFiles(e.target.files));
  for (const event of ["dragenter", "dragover"]) {
    $("#asset-dropzone").addEventListener(event, (e) => { e.preventDefault(); $("#asset-dropzone").classList.add("dragging"); });
  }
  for (const event of ["dragleave", "drop"]) {
    $("#asset-dropzone").addEventListener(event, (e) => { e.preventDefault(); $("#asset-dropzone").classList.remove("dragging"); });
  }
  $("#asset-dropzone").addEventListener("drop", (e) => handleFiles(e.dataTransfer.files));
  $("#picker-cancel").addEventListener("click", () => $("#asset-dialog").close());
  $("#picker-confirm").addEventListener("click", confirmPicker);
  $$("dialog .dialog-close").forEach((button) => button.addEventListener("click", () => button.closest("dialog").close()));
  $$("dialog").forEach((dialog) => dialog.addEventListener("click", (event) => {
    if (event.target === dialog) {
      const rect = dialog.getBoundingClientRect();
      if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) dialog.close();
    }
  }));
  $("#import-project").addEventListener("click", () => $("#import-dialog").showModal());
  $("#import-file").addEventListener("change", (e) => {
    if (e.target.files[0]) importProjectFile(e.target.files[0]);
    e.target.value = "";
  });
  document.addEventListener("keydown", (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
      e.preventDefault();
      generate();
    }
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      saveProject(project);
      toast("工程配置已保存到本机");
    }
  });
  setInterval(() => {
    const percent = preview.camera.zoom * 100;
    $("#zoom-label").textContent = percent < 1 ? `${percent.toFixed(1)}%` : `${Math.round(percent)}%`;
  }, 200);
}

function stepState(direction) {
  const enabled = project.states.filter((s) => s.enabled !== false);
  const index = enabled.findIndex((s) => s.id === selectedStateId);
  const next = enabled[(index + direction + enabled.length) % enabled.length];
  if (next) selectState(next.id);
}

async function init() {
  await loadV52Assets();
  const saved = loadProject();
  if (saved) {
    try {
      project = saved;
      if (![3, 4].includes(Number(project.layerCount)) || !Array.isArray(project.layers) || !Array.isArray(project.states)) throw new Error("bad project");
    } catch {
      project = createDefaultProject();
    }
  }
  // 必须先替换旧 demo ID，再由 syncStates 识别真正的用户自定义覆盖。
  const migrated = migrateResourceBindings(project);
  syncStates(project);
  selectOnlyState(project.states.find((s) => s.enabled !== false)?.id || project.states[0]?.id);
  if (migrated) saveProject(project);
  try {
    uploadAssets = await getAllAssets();
  } catch (error) {
    console.warn("素材库读取失败", error);
    uploadAssets = [];
    toast("素材库无法读取，本次仍可使用内置素材", "error");
  }
  bindGlobal();
  renderAll();
  await generate({ notify: false });
  setTimeout(() => toast("已生成地图；勾选多州后可批量设置一级底图、二级杂色、三级山河和四级资源", "success", 4200), 500);
}

init();
