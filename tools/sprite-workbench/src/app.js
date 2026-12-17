import {
  $, $$, el, clearElement,
  toast, promptDialog, confirmDialog, setLoading, formatDate,
} from './ui.js';
import {
  clamp, uid, loadImage, createCanvas, canvasFromSource, imageDataFromCanvas,
  canvasToBlob, downloadBlob, downloadText, sanitizeFilename,
  debounce,
} from './image-utils.js';
import {
  SEGMENT_DEFAULTS, segmentImage, suggestBackgroundColor, extractManualRegions,
} from './segmentation.js';
import { extractFeatures, groupBySimilarity, nearestAssets, normalizeStoredFeatures } from './similarity.js';
import {
  DEFAULT_ADJUSTMENTS, normalizeAdjustments, renderAssetImage,
} from './image-edit.js';
import { renderScene } from './scene.js';
import { createZip } from './zip.js';
import {
  saveAsset, saveAssets, getAllAssets, deleteAssetRecord,
  loadWorkspace, saveWorkspace, saveSource, loadSource, replaceProjectRecords,
} from './storage.js';

const PROJECT_FORMAT = 'f2-sprite-workbench';
const PROJECT_VERSION = 1;

const state = {
  view: 'split',
  assets: [],
  categories: [],
  activeCategory: 'all',
  selectedAssetIds: new Set(),
  activeAssetId: null,
  search: '',
  sourceCanvas: null,
  sourceName: '',
  sourceDataUrl: '',
  sourceScale: 1,
  sourceFitScale: 1,
  candidates: [],
  segmentSettings: { ...SEGMENT_DEFAULTS },
  segmentResult: null,
  segmentTool: 'auto',
  manualRegions: [],
  activePointer: null,
  scene: {
    width: 1280,
    height: 720,
    background: '#17211b',
    backgroundMode: 'color',
    grid: true,
    items: [],
  },
  selectedItemId: null,
  canvasScale: 0.7,
  canvasFitScale: 0.7,
  history: [],
  historyEntries: [],
  historyIndex: -1,
  sceneInteraction: null,
  inspectorTab: 'asset',
  images: new Map(),
  rendered: new Map(),
  busy: false,
  storageAvailable: true,
};

const sourceCtx = $('#sourceCanvas').getContext('2d');
const selectionCtx = $('#selectionCanvas').getContext('2d');
let persistSceneDebounced;

function nextTick() {
  return new Promise((resolve) => requestAnimationFrame(() => resolve()));
}

function categoryById(id) {
  return state.categories.find((category) => category.id === id);
}

function activeCategoryName() {
  if (state.activeCategory === 'all') return '全部素材';
  if (state.activeCategory === 'uncategorized') return '未分类';
  return categoryById(state.activeCategory)?.name || '全部素材';
}

function filteredAssets() {
  const query = state.search.trim().toLocaleLowerCase('zh-CN');
  return state.assets
    .filter((asset) => {
      if (state.activeCategory === 'uncategorized' && asset.categoryId) return false;
      if (!['all', 'uncategorized'].includes(state.activeCategory) && asset.categoryId !== state.activeCategory) return false;
      if (query && !`${asset.name} ${categoryById(asset.categoryId)?.name || ''}`.toLocaleLowerCase('zh-CN').includes(query)) return false;
      return true;
    })
    .sort((a, b) => (b.createdAt || 0) - (a.createdAt || 0));
}

function activeAsset() {
  return state.assets.find((asset) => asset.id === state.activeAssetId) || null;
}

function selectedItems() {
  return state.scene.items.filter((item) => item.id === state.selectedItemId);
}

function markDirty() {
  persistSceneDebounced?.();
}

function snapshotScene() {
  return JSON.stringify(state.scene.items);
}

function resetHistory() {
  state.history = [snapshotScene()];
  state.historyEntries = [{ mergeKey: '', time: Date.now() }];
  state.historyIndex = 0;
  updateHistoryButtons();
}

function commitSceneChange({ mergeKey = '', force = false } = {}) {
  const snapshot = snapshotScene();
  const current = state.history[state.historyIndex];
  if (!force && snapshot === current) return;
  const now = Date.now();
  const last = state.history[state.historyIndex];
  const previousEntry = state.historyEntries?.[state.historyIndex];
  if (mergeKey && previousEntry?.mergeKey === mergeKey && now - previousEntry.time < 700 && !force) {
    state.history[state.historyIndex] = snapshot;
    state.historyEntries[state.historyIndex] = { mergeKey, time: now };
  } else {
    state.history = state.history.slice(0, state.historyIndex + 1);
    state.history.push(snapshot);
    state.historyIndex = state.history.length - 1;
    state.historyEntries = state.historyEntries.slice(0, state.historyIndex);
    state.historyEntries[state.historyIndex] = { mergeKey, time: now };
    if (state.history.length > 60) {
      state.history.shift();
      state.historyEntries.shift();
      state.historyIndex--;
    }
  }
  if (last === undefined) resetHistory();
  markDirty();
  updateHistoryButtons();
}

function undoScene() {
  if (state.historyIndex <= 0) return;
  state.historyIndex--;
  state.scene.items = JSON.parse(state.history[state.historyIndex]);
  if (!state.scene.items.some((item) => item.id === state.selectedItemId)) state.selectedItemId = null;
  refreshSceneUI();
  markDirty();
}

function redoScene() {
  if (state.historyIndex >= state.history.length - 1) return;
  state.historyIndex++;
  state.scene.items = JSON.parse(state.history[state.historyIndex]);
  refreshSceneUI();
  markDirty();
}

function updateHistoryButtons() {
  $('#undoSceneBtn').disabled = state.historyIndex <= 0;
}

async function ensureAssetImage(asset) {
  if (!asset) return null;
  if (state.images.has(asset.id)) return state.images.get(asset.id);
  const image = await loadImage(asset.dataUrl);
  state.images.set(asset.id, image);
  return image;
}

async function getRenderedAsset(asset) {
  if (!asset) return null;
  const key = JSON.stringify(asset.adjustments || {});
  const cached = state.rendered.get(asset.id);
  if (cached?.key === key) return cached.canvas;
  const image = await ensureAssetImage(asset);
  const canvas = renderAssetImage(image, asset.adjustments);
  state.rendered.set(asset.id, { key, canvas });
  return canvas;
}

function invalidateAssetRender(assetId) {
  state.rendered.delete(assetId);
}

async function refreshAssetThumbnails(container = $('#assetGrid')) {
  const images = $$('img[data-asset-id]', container);
  await Promise.all(images.map(async (img) => {
    const asset = state.assets.find((entry) => entry.id === img.dataset.assetId);
    if (!asset) return;
    try {
      const canvas = await getRenderedAsset(asset);
      img.src = canvas.toDataURL('image/png');
    } catch (error) {
      console.warn('素材缩略图失败', error);
    }
  }));
}

function renderCategories() {
  const list = $('#categoryList');
  clearElement(list);
  const entries = [
    { id: 'all', name: '全部素材', icon: '▦', count: state.assets.length },
    { id: 'uncategorized', name: '未分类', icon: '◇', count: state.assets.filter((a) => !a.categoryId).length },
    ...state.categories.map((category) => ({
      ...category,
      count: state.assets.filter((asset) => asset.categoryId === category.id).length,
    })),
  ];
  for (const category of entries) {
    const button = document.createElement('button');
    button.className = `category-item${state.activeCategory === category.id ? ' active' : ''}`;
    button.dataset.categoryId = category.id;
    button.setAttribute('role', 'listitem');
    button.title = category.id === 'all' ? '显示全部素材' : `显示${category.name}；可将素材拖到此处`;
    const swatch = el('i', 'category-swatch');
    swatch.style.background = category.color || (category.id === 'uncategorized' ? '#647169' : '#74c7ad');
    button.append(swatch);
    const name = el('span', 'category-name', category.name);
    button.append(name, el('span', 'category-count', String(category.count)));
    if (!['all', 'uncategorized'].includes(category.id)) {
      const menu = el('span', 'category-menu', '···');
      menu.title = '重命名或删除分类';
      menu.addEventListener('click', (event) => {
        event.stopPropagation();
        categoryMenu(category, menu);
      });
      button.append(menu);
    }
    button.addEventListener('click', () => {
      state.activeCategory = category.id;
      state.selectedAssetIds.clear();
      state.activeAssetId = null;
      renderAllLibrary();
    });
    button.addEventListener('dragover', (event) => {
      if (category.id === 'all') return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'move';
      button.classList.add('drop-target');
    });
    button.addEventListener('dragleave', () => button.classList.remove('drop-target'));
    button.addEventListener('drop', async (event) => {
      event.preventDefault();
      button.classList.remove('drop-target');
      const categoryId = category.id === 'uncategorized' ? null : category.id;
      const assetId = event.dataTransfer.getData('application/x-asset-id');
      let ids = [...state.selectedAssetIds];
      if (assetId && !ids.includes(assetId)) ids = [assetId];
      if (!ids.length) return;
      await moveAssetsToCategory(ids, categoryId);
    });
    list.append(button);
  }
}

function categoryMenu(category, anchor) {
  const menu = document.createElement('div');
  menu.className = 'context-menu';
  menu.style.position = 'fixed';
  const rect = anchor.getBoundingClientRect();
  menu.style.left = `${Math.min(window.innerWidth - 160, rect.left - 100)}px`;
  menu.style.top = `${rect.bottom + 3}px`;
  const rename = el('button', '', '重命名分类');
  const remove = el('button', 'danger', '删除分类（保留素材）');
  menu.append(rename, remove);
  document.body.append(menu);
  const close = () => menu.remove();
  setTimeout(() => document.addEventListener('click', close, { once: true }), 0);
  rename.addEventListener('click', async (event) => {
    event.stopPropagation();
    close();
    const name = await promptDialog({ title: '重命名分类', value: category.name, confirmText: '保存' });
    if (!name || name === category.name) return;
    category.name = name;
    markDirty();
    renderAllLibrary();
    renderInspector();
    toast(`分类已重命名为“${name}”`, 'success');
  });
  remove.addEventListener('click', async (event) => {
    event.stopPropagation();
    close();
    const confirmed = await confirmDialog({
      title: '删除分类？',
      message: '分类会被删除，其中的素材将移回“未分类”，不会删除素材或画布实例。',
      confirmText: '删除分类',
      danger: true,
    });
    if (!confirmed) return;
    state.assets.forEach((asset) => {
      if (asset.categoryId === category.id) asset.categoryId = null;
    });
    state.categories = state.categories.filter((entry) => entry.id !== category.id);
    if (state.activeCategory === category.id) state.activeCategory = 'all';
    await saveAssets(state.assets.filter((asset) => asset.categoryId === null));
    markDirty();
    renderAllLibrary();
    renderInspector();
    toast('分类已删除，素材已移回未分类。');
  });
}

function renderAssetGrid() {
  const grid = $('#assetGrid');
  clearElement(grid);
  const assets = filteredAssets();
  $('#assetCount').textContent = `${state.assets.length} 个素材`;
  $('#libraryHint').textContent = state.search ? `搜索：${state.search}` : activeCategoryName();
  $('#libraryEmpty').hidden = state.assets.length !== 0 || assets.length !== 0;
  if (!state.assets.length) {
    $('#libraryEmpty').querySelector('p').textContent = '还没有素材';
    $('#libraryEmpty').querySelector('span').textContent = '打开整图并分割，或点击“试用示例图”快速体验。';
  } else if (!assets.length) {
    $('#libraryEmpty').hidden = false;
    $('#libraryEmpty').querySelector('p').textContent = '这里没有匹配素材';
    $('#libraryEmpty').querySelector('span').textContent = '尝试其他搜索词或切换分类。';
  }
  for (const asset of assets) {
    const card = document.createElement('div');
    card.className = `asset-card${state.selectedAssetIds.has(asset.id) ? ' selected' : ''}`;
    card.dataset.assetId = asset.id;
    card.draggable = true;
    card.tabIndex = 0;
    card.setAttribute('role', 'button');
    card.setAttribute('aria-label', `${asset.name}，${asset.width} × ${asset.height}`);
    card.title = `${asset.name}\n${asset.width} × ${asset.height} · 点击选中，双击加入画布，拖入分类`;
    const thumb = el('div', 'asset-thumb');
    const image = document.createElement('img');
    image.dataset.assetId = asset.id;
    image.alt = asset.name;
    image.loading = 'lazy';
    thumb.append(image);
    thumb.append(el('span', 'asset-check', '✓'));
    const category = categoryById(asset.categoryId);
    if (category) {
      const dot = el('i', 'asset-category-dot');
      dot.style.background = category.color || '#74c7ad';
      dot.title = category.name;
      thumb.append(dot);
    }
    const meta = el('div', 'asset-meta');
    meta.append(el('span', 'asset-name', asset.name));
    meta.append(el('span', 'asset-size', `${asset.width} × ${asset.height}`));
    card.append(thumb, meta);
    card.addEventListener('click', (event) => selectAsset(asset.id, event));
    card.addEventListener('dblclick', () => addAssetToCanvas(asset.id));
    card.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        if (event.key === 'Enter') addAssetToCanvas(asset.id);
        else selectAsset(asset.id, event);
      }
    });
    card.addEventListener('dragstart', (event) => {
      if (!state.selectedAssetIds.has(asset.id)) selectAsset(asset.id, event);
      event.dataTransfer.setData('application/x-asset-id', asset.id);
      event.dataTransfer.effectAllowed = 'copyMove';
      card.classList.add('dragging');
    });
    card.addEventListener('dragend', () => card.classList.remove('dragging'));
    grid.append(card);
  }
  const selectedVisible = assets.filter((asset) => state.selectedAssetIds.has(asset.id));
  $('#selectAllBtn').textContent = selectedVisible.length === assets.length && assets.length ? '取消全选' : '全选';
  $('#selectAllBtn').disabled = !assets.length;
  $('#batchExportBtn').textContent = selectedVisible.length > 1 ? `导出 ${selectedVisible.length} 个` : '导出 PNG';
  refreshAssetThumbnails(grid);
  updateSelectionInfo();
}

function renderAllLibrary() {
  renderCategories();
  renderAssetGrid();
  renderInspector();
}

function selectAsset(assetId, event = {}) {
  if (event.shiftKey) {
    const visible = filteredAssets();
    const index = visible.findIndex((asset) => asset.id === assetId);
    const anchorIndex = visible.findIndex((asset) => asset.id === state.activeAssetId);
    if (index >= 0 && anchorIndex >= 0) {
      const [from, to] = [Math.min(index, anchorIndex), Math.max(index, anchorIndex)];
      if (!event.ctrlKey && !event.metaKey) state.selectedAssetIds.clear();
      visible.slice(from, to + 1).forEach((asset) => state.selectedAssetIds.add(asset.id));
    } else state.selectedAssetIds.add(assetId);
  } else if (event.ctrlKey || event.metaKey) {
    if (state.selectedAssetIds.has(assetId)) state.selectedAssetIds.delete(assetId);
    else state.selectedAssetIds.add(assetId);
  } else {
    state.selectedAssetIds = new Set([assetId]);
  }
  state.activeAssetId = assetId;
  state.inspectorTab = 'asset';
  syncInspectorTabs();
  renderAssetGrid();
  renderInspector();
}

async function moveAssetsToCategory(ids, categoryId) {
  const idSet = new Set(ids);
  const moved = state.assets.filter((asset) => idSet.has(asset.id));
  if (!moved.length) return;
  moved.forEach((asset) => { asset.categoryId = categoryId; });
  try {
    await saveAssets(moved);
    if (!['all', 'uncategorized'].includes(state.activeCategory) && state.activeCategory !== categoryId) {
      ids.forEach((id) => state.selectedAssetIds.delete(id));
      if (idSet.has(state.activeAssetId) && !state.selectedAssetIds.has(state.activeAssetId)) {
        state.activeAssetId = filteredAssets()[0]?.id || null;
      }
    }
    markDirty();
    renderAllLibrary();
    renderInspector();
    toast(`已将 ${moved.length} 个素材移至${categoryId ? categoryById(categoryId)?.name : '未分类'}。`, 'success');
  } catch (error) {
    toast(`移动分类失败：${error.message}`, 'error');
  }
}

async function createCategory({ name = '', color = '#74c7ad', assets = [], persist = true } = {}) {
  const category = {
    id: uid('cat'),
    name: name || `新分类 ${state.categories.length + 1}`,
    color,
    createdAt: Date.now(),
  };
  state.categories.push(category);
  if (assets.length) {
    assets.forEach((asset) => { asset.categoryId = category.id; });
    if (persist) await saveAssets(assets);
  }
  markDirty();
  return category;
}

function renderInspector() {
  syncInspectorTabs();
  const container = $('#inspectorContent');
  clearElement(container);
  if (state.inspectorTab === 'scene') {
    renderSceneInspector(container);
  } else {
    renderAssetInspector(container);
  }
  if (state.view === 'split') renderSegmentSettings(container);
}

function syncInspectorTabs() {
  $('#assetInspectorTab').classList.toggle('active', state.inspectorTab === 'asset');
  $('#sceneInspectorTab').classList.toggle('active', state.inspectorTab === 'scene');
}

function emptyInspector(iconText, title, detail) {
  const wrapper = el('div', 'inspector-empty');
  wrapper.append(el('span', 'large-icon', iconText), document.createTextNode(title));
  if (detail) wrapper.append(el('br'), document.createTextNode(detail));
  return wrapper;
}

function renderAssetInspector(container) {
  const asset = activeAsset();
  if (!asset) {
    if (state.selectedAssetIds.size > 1) {
      const section = el('div', 'inspector-section');
      section.append(el('h3', '', `已选择 ${state.selectedAssetIds.size} 个素材`));
      const categorySelect = document.createElement('select');
      categorySelect.append(new Option('移动到未分类', ''));
      state.categories.forEach((category) => categorySelect.append(new Option(category.name, category.id)));
      const row = el('div', 'form-row');
      row.append(el('label', '', '批量分类'), categorySelect);
      section.append(row);
      const move = el('button', 'btn small primary', '应用到所选素材');
      move.addEventListener('click', () => moveAssetsToCategory([...state.selectedAssetIds], categorySelect.value || null));
      section.append(move);
      const remove = el('button', 'btn small danger-text', '删除所选素材');
      remove.style.marginTop = '10px';
      remove.addEventListener('click', deleteSelectedAssets);
      section.append(remove);
      container.append(section);
      return;
    }
    container.append(emptyInspector('◇', '未选择素材', '点击左侧素材查看属性，或从识别结果入库。'));
    return;
  }

  const preview = el('div', 'inspector-preview');
  const image = document.createElement('img');
  image.alt = asset.name;
  preview.append(image);
  getRenderedAsset(asset).then((canvas) => { image.src = canvas.toDataURL('image/png'); });
  container.append(preview);

  const identity = el('section', 'inspector-section');
  identity.append(el('h3', '', '基础信息'));
  const nameInput = document.createElement('input');
  nameInput.type = 'text';
  nameInput.value = asset.name;
  nameInput.maxLength = 60;
  nameInput.addEventListener('change', async () => {
    const name = nameInput.value.trim();
    if (!name) { nameInput.value = asset.name; return; }
    asset.name = name;
    await saveAsset(asset);
    markDirty();
    renderAllLibrary();
    toast('素材名称已保存。');
  });
  const nameRow = el('div', 'form-row');
  nameRow.append(el('label', '', '名称'), nameInput);
  const categorySelect = document.createElement('select');
  categorySelect.append(new Option('未分类', ''));
  state.categories.forEach((category) => categorySelect.append(new Option(category.name, category.id)));
  const selectedIds = state.selectedAssetIds.has(asset.id) && state.selectedAssetIds.size > 1
    ? [...state.selectedAssetIds]
    : [asset.id];
  const batch = selectedIds.length > 1;
  categorySelect.value = batch ? '' : (asset.categoryId || '');
  if (batch) categorySelect.options[0].textContent = `移动 ${selectedIds.length} 个到…`;
  categorySelect.addEventListener('change', () => {
    if (!categorySelect.value && batch) return;
    moveAssetsToCategory(selectedIds, categorySelect.value || null);
  });
  const categoryRow = el('div', 'form-row');
  categoryRow.append(el('label', '', batch ? `批量分类 (${selectedIds.length})` : '所属分类'), categorySelect);
  identity.append(nameRow, categoryRow);
  const meta = el('div', 'metadata-list');
  meta.append(
    metaItem('原始裁切', `${asset.width} × ${asset.height}`),
    metaItem('来源坐标', `${asset.sourceX}, ${asset.sourceY}`),
    metaItem('提取方式', asset.manual ? '手动补选' : '连通域'),
    metaItem('入库时间', formatDate(asset.createdAt)),
  );
  identity.append(meta);
  container.append(identity);

  const adjust = el('section', 'inspector-section');
  adjust.append(el('h3', '', '素材调整', '作用于素材原型'));
  const a = normalizeAdjustments(asset.adjustments);
  const range = (key, label, min, max, unit = '') => {
    const field = el('div', 'form-row');
    field.append(el('label', '', label));
    const rangeWrap = el('div', 'range-field');
    const input = document.createElement('input');
    input.type = 'range';
    input.min = min;
    input.max = max;
    input.value = a[key];
    const output = el('output', '', String(a[key]));
    output.dataset.unit = unit;
    rangeWrap.append(input, output);
    field.append(rangeWrap);
    input.addEventListener('input', () => {
      output.textContent = input.value;
      scheduleAssetAdjustment(asset, { [key]: Number(input.value) });
    });
    adjust.append(field);
  };
  range('hue', '色相', -180, 180, '°');
  range('saturation', '饱和度', 0, 250, '%');
  range('brightness', '亮度', 20, 220, '%');
  range('contrast', '对比度', 20, 220, '%');
  range('scaleX', '水平缩放', 10, 400, '%');
  range('scaleY', '垂直缩放', 10, 400, '%');

  const tintRow = el('div', 'form-row');
  tintRow.append(el('label', '', '叠色'));
  const tintWrap = el('div', 'range-field');
  const tint = document.createElement('input');
  tint.type = 'color';
  tint.value = a.tint || '#e7b85c';
  const tintStrength = document.createElement('input');
  tintStrength.type = 'range';
  tintStrength.min = 0;
  tintStrength.max = 100;
  tintStrength.value = a.tintStrength;
  const tintOutput = el('output', '', String(a.tintStrength));
  tintOutput.dataset.unit = '%';
  tintWrap.append(tintStrength, tintOutput);
  tintRow.append(tint, tintWrap);
  adjust.append(tintRow);
  const updateTint = () => {
    tintOutput.textContent = tintStrength.value;
    scheduleAssetAdjustment(asset, { tint: tint.value, tintStrength: Number(tintStrength.value) });
  };
  tint.addEventListener('input', updateTint);
  tintStrength.addEventListener('input', updateTint);

  const flipRow = el('div', 'form-row');
  flipRow.append(el('span', 'label', '翻转'));
  const checks = el('div', 'inline-checks');
  const flipX = checkbox('水平', a.flipX, (checked) => scheduleAssetAdjustment(asset, { flipX: checked }));
  const flipY = checkbox('垂直', a.flipY, (checked) => scheduleAssetAdjustment(asset, { flipY: checked }));
  checks.append(flipX.label, flipY.label);
  flipRow.append(checks);
  adjust.append(flipRow);

  const rotateRow = el('div', 'form-row');
  rotateRow.append(el('label', '', '旋转'));
  const rotateWrap = el('div', 'range-field');
  const rotation = document.createElement('input');
  rotation.type = 'range';
  rotation.min = -180;
  rotation.max = 180;
  rotation.value = a.rotation;
  const rotationOutput = el('output', '', String(a.rotation));
  rotationOutput.dataset.unit = '°';
  rotateWrap.append(rotation, rotationOutput);
  rotateRow.append(rotateWrap);
  rotation.addEventListener('input', () => {
    rotationOutput.textContent = rotation.value;
    scheduleAssetAdjustment(asset, { rotation: Number(rotation.value) });
  });
  adjust.append(rotateRow);

  const quick = el('div', 'button-row three');
  const left = el('button', 'btn small', '↶ -90°');
  const right = el('button', 'btn small', '+90° ↷');
  const reset = el('button', 'btn small', '重置');
  left.addEventListener('click', () => updateAssetAdjustments(asset, { rotation: normalizeAdjustments(asset.adjustments).rotation - 90 }));
  right.addEventListener('click', () => updateAssetAdjustments(asset, { rotation: normalizeAdjustments(asset.adjustments).rotation + 90 }));
  reset.addEventListener('click', () => updateAssetAdjustments(asset, { ...DEFAULT_ADJUSTMENTS }));
  quick.append(left, right, reset);
  adjust.append(quick);
  container.append(adjust);

  const actions = el('section', 'inspector-section');
  const add = el('button', 'btn small accent', '添加到组装画布');
  add.style.width = '100%';
  add.addEventListener('click', () => addAssetToCanvas(asset.id));
  const exportRow = el('div', 'button-row');
  const exportOne = el('button', 'btn small', '导出此素材 PNG');
  const remove = el('button', 'btn small danger', '删除');
  exportOne.addEventListener('click', () => exportAssets([asset]));
  remove.addEventListener('click', deleteSelectedAssets);
  exportRow.append(exportOne, remove);
  actions.append(add, exportRow);
  container.append(actions);

  const similar = nearestAssets(asset, state.assets, 6);
  if (similar.length) {
    const section = el('section', 'inspector-section');
    section.append(el('h3', '', '外观相近', '点击设为当前素材'));
    const grid = el('div', 'similar-list');
    for (const entry of similar.slice(0, 3)) {
      const button = el('button', 'similar-item');
      button.title = `${entry.asset.name} · 距离 ${entry.distance.toFixed(3)}`;
      const img = document.createElement('img');
      img.alt = '';
      getRenderedAsset(entry.asset).then((canvas) => { img.src = canvas.toDataURL('image/png'); });
      button.append(img, el('span', '', entry.asset.name));
      button.addEventListener('click', () => selectAsset(entry.asset.id));
      grid.append(button);
    }
    section.append(grid);
    container.append(section);
  }
}

function metaItem(label, value) {
  const wrapper = document.createElement('div');
  wrapper.append(label, el('strong', '', value));
  return wrapper;
}

function checkbox(labelText, checked, onChange) {
  const label = document.createElement('label');
  const input = document.createElement('input');
  input.type = 'checkbox';
  input.checked = checked;
  input.addEventListener('change', () => onChange(input.checked));
  label.append(input, document.createTextNode(labelText));
  return { input, label };
}

const adjustmentTimers = new Map();
const pendingAssetSaves = new Map();
function scheduleAssetAdjustment(asset, patch = {}) {
  Object.assign(asset.adjustments || (asset.adjustments = {}), patch);
  invalidateAssetRender(asset.id);
  pendingAssetSaves.set(asset.id, asset);
  clearTimeout(adjustmentTimers.get(asset.id));
  adjustmentTimers.set(asset.id, setTimeout(async () => {
    try {
      await saveAsset(asset);
      pendingAssetSaves.delete(asset.id);
      markDirty();
      const cardImg = $(`img[data-asset-id="${CSS.escape(asset.id)}"]`, $('#assetGrid'));
      if (cardImg) cardImg.src = (await getRenderedAsset(asset)).toDataURL('image/png');
    } catch (error) {
      toast(`素材调整保存失败：${error.message}，请及时导出工程。`, 'error');
    }
  }, 180));
  const preview = $('.inspector-preview img');
  if (preview && activeAsset()?.id === asset.id) {
    getRenderedAsset(asset).then((canvas) => { preview.src = canvas.toDataURL('image/png'); });
  }
  debouncedSceneRedraw();
}

async function updateAssetAdjustments(asset, patch) {
  asset.adjustments = normalizeAdjustments({ ...asset.adjustments, ...patch });
  invalidateAssetRender(asset.id);
  await saveAsset(asset);
  markDirty();
  renderInspector();
  renderAssetGrid();
  await refreshScene();
}

async function deleteSelectedAssets() {
  const ids = state.activeAssetId ? [...new Set([...state.selectedAssetIds, state.activeAssetId])] : [...state.selectedAssetIds];
  if (!ids.length) return;
  const instanceCount = state.scene.items.filter((item) => ids.includes(item.assetId)).length;
  const confirmed = await confirmDialog({
    title: `删除 ${ids.length} 个素材？`,
    message: instanceCount
      ? `画布中有 ${instanceCount} 个实例正在使用这些素材。素材删除后，相关实例也会从画布移除。建议先导出工程备份。`
      : '删除后无法撤销，但可以重新从原图提取；建议先导出工程备份。',
    confirmText: '删除素材',
    danger: true,
  });
  if (!confirmed) return;
  state.assets = state.assets.filter((asset) => !ids.includes(asset.id));
  state.scene.items = state.scene.items.filter((item) => !ids.includes(item.assetId));
  ids.forEach((id) => {
    state.images.delete(id);
    state.rendered.delete(id);
    state.selectedAssetIds.delete(id);
    deleteAssetRecord(id).catch((error) => toast(`本地删除失败：${error.message}`, 'error'));
  });
  if (ids.includes(state.activeAssetId)) state.activeAssetId = null;
  resetHistory();
  renderAllLibrary();
  await refreshScene();
  markDirty();
  toast(`已删除 ${ids.length} 个素材。`);
}

function renderSceneInspector(container) {
  const scene = state.scene;
  const settings = el('section', 'inspector-section');
  settings.append(el('h3', '', '画布设置'));
  const width = numberField('宽度', scene.width, 64, 8192, async (value) => {
    scene.width = clamp(Math.round(value), 64, 8192);
    markDirty();
    await refreshScene(true);
    renderInspector();
  });
  const height = numberField('高度', scene.height, 64, 8192, async (value) => {
    scene.height = clamp(Math.round(value), 64, 8192);
    markDirty();
    await refreshScene(true);
    renderInspector();
  });
  settings.append(width.row, height.row);
  const background = document.createElement('input');
  background.type = 'color';
  background.value = scene.background || '#17211b';
  background.addEventListener('input', async () => {
    scene.background = background.value;
    markDirty();
    await refreshScene();
  });
  const bgRow = el('div', 'form-row');
  bgRow.append(el('label', '', '背景色'), background);
  settings.append(bgRow);
  const bgMode = document.createElement('select');
  bgMode.append(new Option('纯色背景', 'color'), new Option('透明背景', 'transparent'));
  bgMode.value = scene.backgroundMode;
  bgMode.addEventListener('change', async () => {
    scene.backgroundMode = bgMode.value;
    markDirty();
    await refreshScene();
  });
  const modeRow = el('div', 'form-row');
  modeRow.append(el('label', '', '导出背景'), bgMode);
  settings.append(modeRow);
  const grid = checkbox('显示对齐网格', scene.grid, async (checked) => {
    scene.grid = checked;
    markDirty();
    await refreshScene();
  });
  settings.append(grid.label);
  container.append(settings);

  const item = state.scene.items.find((entry) => entry.id === state.selectedItemId);
  if (item) {
    const section = el('section', 'inspector-section');
    const asset = state.assets.find((entry) => entry.id === item.assetId);
    section.append(el('h3', '', '实例变换', asset?.name || '素材'));
    const x = numberField('X', item.x, -8192, 16384, (value) => updateItemField(item, 'x', value));
    const y = numberField('Y', item.y, -8192, 16384, (value) => updateItemField(item, 'y', value));
    section.append(x.row, y.row);
    const scale = numberField('缩放', item.scale * 100, 5, 1600, (value) => updateItemField(item, 'scale', value / 100));
    const rotation = numberField('旋转', item.rotation, -360, 360, (value) => updateItemField(item, 'rotation', value));
    section.append(scale.row, rotation.row);
    const opacity = el('div', 'form-row');
    opacity.append(el('label', '', '不透明度'));
    const range = el('div', 'range-field');
    const input = document.createElement('input');
    input.type = 'range';
    input.min = 5;
    input.max = 100;
    input.value = Math.round(item.opacity * 100);
    const output = el('output', '', String(Math.round(item.opacity * 100)));
    output.dataset.unit = '%';
    input.addEventListener('input', () => {
      output.textContent = input.value;
      updateItemField(item, 'opacity', Number(input.value) / 100, true);
    });
    range.append(input, output);
    opacity.append(range);
    section.append(opacity);
    const visible = checkbox('在画布中显示', item.visible, (checked) => updateItemField(item, 'visible', checked));
    section.append(visible.label);
    const buttons = el('div', 'button-row three');
    const front = el('button', 'btn small', '置顶');
    const back = el('button', 'btn small', '置底');
    const duplicate = el('button', 'btn small', '复制');
    front.addEventListener('click', () => moveItemLayer(item.id, 'front'));
    back.addEventListener('click', () => moveItemLayer(item.id, 'back'));
    duplicate.addEventListener('click', duplicateSelectedItem);
    buttons.append(front, back, duplicate);
    section.append(buttons);
    container.append(section);
  }

  const layers = el('section', 'inspector-section');
  layers.append(el('h3', '', `图层 · ${state.scene.items.length}`, '上层覆盖下层'));
  if (!state.scene.items.length) layers.append(el('p', 'muted', '还没有实例。从左侧拖入素材。'));
  const list = el('div', 'layer-list');
  [...state.scene.items].reverse().forEach((item) => {
    const asset = state.assets.find((entry) => entry.id === item.assetId);
    if (!asset) return;
    const row = el('div', `layer-item${item.id === state.selectedItemId ? ' active' : ''}`);
    const img = document.createElement('img');
    getRenderedAsset(asset).then((canvas) => { img.src = canvas.toDataURL('image/png'); });
    row.append(img, el('span', '', asset.name));
    const eye = el('button', '', item.visible ? '◉' : '○');
    eye.title = item.visible ? '隐藏' : '显示';
    eye.addEventListener('click', (event) => {
      event.stopPropagation();
      updateItemField(item, 'visible', !item.visible);
    });
    row.append(eye);
    row.addEventListener('click', () => {
      state.selectedItemId = item.id;
      refreshSceneUI();
    });
    list.append(row);
  });
  layers.append(list);
  if (state.scene.items.length) {
    const clear = el('button', 'btn small danger', '清空画布');
    clear.style.marginTop = '12px';
    clear.style.width = '100%';
    clear.addEventListener('click', clearCanvas);
    layers.append(clear);
  }
  container.append(layers);
}

function numberField(labelText, value, min, max, onChange) {
  const row = el('div', 'form-row');
  const label = el('label', '', labelText);
  const input = document.createElement('input');
  input.type = 'number';
  input.min = min;
  input.max = max;
  input.step = labelText === '缩放' ? 1 : 1;
  input.value = Math.round(value * 100) / 100;
  input.addEventListener('change', () => {
    const next = clamp(Number(input.value), min, max);
    if (!Number.isFinite(next)) { input.value = value; return; }
    onChange(next);
  });
  input.addEventListener('keydown', (event) => { if (event.key === 'Enter') input.blur(); });
  row.append(label, input);
  return { row, input };
}

function updateItemField(item, key, value, merging = false) {
  if (key === 'x' || key === 'y') value = Math.round(value * 10) / 10;
  item[key] = value;
  commitSceneChange({ mergeKey: merging ? `item-${item.id}-${key}` : '' });
  refreshScene();
  if (!merging) renderInspector();
  updateSelectionInfo();
}

function moveItemLayer(itemId, direction) {
  const index = state.scene.items.findIndex((item) => item.id === itemId);
  if (index < 0) return;
  const [item] = state.scene.items.splice(index, 1);
  if (direction === 'front') state.scene.items.push(item);
  else state.scene.items.unshift(item);
  commitSceneChange({ force: true });
  refreshSceneUI();
}

function refreshSceneUI() {
  updateSceneStats();
  updateSelectionInfo();
  updateHistoryButtons();
  renderInspector();
  refreshScene();
}

function updateSceneStats() {
  $('#sceneStats').textContent = `${state.scene.width} × ${state.scene.height} · ${state.scene.items.length} 个实例`;
  $('#assemblyEmpty').hidden = state.scene.items.length > 0;
  $('#duplicateItemBtn').disabled = !state.selectedItemId;
  $('#deleteItemBtn').disabled = !state.selectedItemId;
}

function updateSelectionInfo() {
  if (state.selectedItemId) {
    const item = state.scene.items.find((entry) => entry.id === state.selectedItemId);
    $('#selectionInfo').textContent = item ? `画布实例 · X ${Math.round(item.x)} / Y ${Math.round(item.y)}` : '未选择';
  } else if (state.selectedAssetIds.size) {
    $('#selectionInfo').textContent = `已选 ${state.selectedAssetIds.size} 个素材`;
  } else {
    $('#selectionInfo').textContent = '未选择';
  }
  $('#addSelectedToCanvasBtn').disabled = !state.selectedAssetIds.size && !state.activeAssetId;
}

async function addAssetToCanvas(assetId, position = null) {
  const asset = state.assets.find((entry) => entry.id === assetId);
  if (!asset) return;
  const canvas = await getRenderedAsset(asset);
  const scale = Math.min(1, (state.scene.width * 0.35) / canvas.width, (state.scene.height * 0.35) / canvas.height);
  const offset = (state.scene.items.length % 8) * 18;
  const item = {
    id: uid('item'),
    assetId,
    x: position?.x ?? state.scene.width / 2 + offset,
    y: position?.y ?? state.scene.height / 2 + offset,
    scale: Math.max(0.05, scale),
    rotation: 0,
    opacity: 1,
    visible: true,
  };
  state.scene.items.push(item);
  state.selectedItemId = item.id;
  commitSceneChange({ force: true });
  switchView('assemble');
  await refreshScene(true);
  renderInspector();
  toast(`已添加“${asset.name}”到画布。`);
}

function addSelectedAssetsToCanvas() {
  const ids = state.selectedAssetIds.size ? [...state.selectedAssetIds] : (state.activeAssetId ? [state.activeAssetId] : []);
  ids.slice(0, 30).forEach((id, index) => {
    setTimeout(() => addAssetToCanvasWithoutSwitch(id, index), index * 20);
  });
}

async function addAssetToCanvasWithoutSwitch(assetId, index = 0) {
  const asset = state.assets.find((entry) => entry.id === assetId);
  if (!asset) return;
  const canvas = await getRenderedAsset(asset);
  const scale = Math.min(1, (state.scene.width * 0.3) / canvas.width, (state.scene.height * 0.3) / canvas.height);
  const item = {
    id: uid('item'), assetId,
    x: state.scene.width / 2 + (index % 5) * 24,
    y: state.scene.height / 2 + Math.floor(index / 5) * 24,
    scale: Math.max(0.05, scale), rotation: 0, opacity: 1, visible: true,
  };
  state.scene.items.push(item);
  state.selectedItemId = item.id;
  commitSceneChange();
  refreshSceneUI();
}

function duplicateSelectedItem() {
  const item = state.scene.items.find((entry) => entry.id === state.selectedItemId);
  if (!item) return;
  const copy = { ...item, id: uid('item'), x: item.x + 24, y: item.y + 24 };
  state.scene.items.push(copy);
  state.selectedItemId = copy.id;
  commitSceneChange();
  refreshSceneUI();
  toast('已复制实例。');
}

async function deleteSelectedItem() {
  const item = state.scene.items.find((entry) => entry.id === state.selectedItemId);
  if (!item) return;
  state.scene.items = state.scene.items.filter((entry) => entry.id !== item.id);
  state.selectedItemId = null;
  commitSceneChange();
  refreshSceneUI();
}

async function clearCanvas() {
  if (!state.scene.items.length) return;
  const confirmed = await confirmDialog({
    title: '清空组装画布？',
    message: '画布中的实例将被移除，素材库和分类不会受影响。可通过撤销恢复。',
    confirmText: '清空画布', danger: true,
  });
  if (!confirmed) return;
  state.scene.items = [];
  state.selectedItemId = null;
  commitSceneChange();
  refreshSceneUI();
}

async function refreshScene(resetFit = false) {
  updateSceneStats();
  const canvas = $('#assemblyCanvas');
  canvas.width = state.scene.width;
  canvas.height = state.scene.height;
  canvas.style.aspectRatio = `${state.scene.width} / ${state.scene.height}`;
  const frame = $('#assemblyCanvasFrame');
  frame.style.width = `${Math.max(1, state.scene.width * state.canvasScale)}px`;
  frame.style.height = `${Math.max(1, state.scene.height * state.canvasScale)}px`;
  if (resetFit) fitCanvas();
  await drawScene();
}

async function drawScene() {
  const canvas = $('#assemblyCanvas');
  const ctx = canvas.getContext('2d');
  const renderItems = [];
  for (const item of state.scene.items) {
    if (!item.visible) continue;
    const asset = state.assets.find((entry) => entry.id === item.assetId);
    if (!asset) continue;
    const source = await getRenderedAsset(asset);
    renderItems.push({ item, source });
  }
  renderScene(ctx, state.scene, renderItems, {
    selectedItemId: state.selectedItemId,
    showSelection: true,
    zoom: state.canvasScale,
  });
  $('#canvasZoomLabel').textContent = `${Math.round(state.canvasScale * 100)}%`;
}

const debouncedSceneRedraw = debounce(() => { if (state.view === 'assemble') drawScene(); }, 30);

function fitCanvas() {
  const stage = $('#assemblyStage');
  const availableWidth = Math.max(200, stage.clientWidth - 88);
  const availableHeight = Math.max(160, stage.clientHeight - 88);
  const scale = Math.min(availableWidth / state.scene.width, availableHeight / state.scene.height, 1.6);
  state.canvasFitScale = scale;
  state.canvasScale = scale;
  const frame = $('#assemblyCanvasFrame');
  frame.style.width = `${state.scene.width * scale}px`;
  frame.style.height = `${state.scene.height * scale}px`;
  $('#canvasZoomLabel').textContent = `${Math.round(scale * 100)}%`;
  requestAnimationFrame(() => {
    const scroll = $('#assemblyScroll');
    scroll.scrollLeft = Math.max(0, (scroll.scrollWidth - scroll.clientWidth) / 2);
    scroll.scrollTop = Math.max(0, (scroll.scrollHeight - scroll.clientHeight) / 2);
  });
  drawScene();
}

function switchView(view) {
  state.view = view;
  $('#splitView').hidden = view !== 'split';
  $('#assembleView').hidden = view !== 'assemble';
  $$('.workflow-step').forEach((button) => button.classList.toggle('active', button.dataset.view === view));
  if (view === 'assemble') {
    refreshScene(true);
    state.inspectorTab = state.selectedItemId ? 'scene' : 'asset';
    if (!state.selectedItemId && !activeAsset()) state.inspectorTab = 'scene';
    renderInspector();
  } else {
    renderInspector();
    requestAnimationFrame(fitSource);
    drawSelectionOverlay();
  }
}

// ---- Source image and segmentation ----
function setSourceCanvas(canvas, name = '未命名图片', dataUrl = '') {
  state.sourceCanvas = canvas;
  state.sourceName = name;
  state.sourceDataUrl = dataUrl || canvas.toDataURL('image/png');
  state.candidates = [];
  state.segmentResult = null;
  state.manualRegions = [];
  $('#sourceEmpty').hidden = true;
  $('#sourceCanvasWrap').hidden = false;
  $('#sourceZoom').hidden = false;
  $('#sourceCanvas').width = canvas.width;
  $('#sourceCanvas').height = canvas.height;
  sourceCtx.clearRect(0, 0, canvas.width, canvas.height);
  sourceCtx.drawImage(canvas, 0, 0);
  $('#selectionCanvas').width = canvas.width;
  $('#selectionCanvas').height = canvas.height;
  $('#previewBadge').hidden = true;
  $('#candidateSummary').textContent = '参数已更新，点击“开始识别”生成候选；手动补选无需重新自动识别。';
  $('#importCandidatesBtn').disabled = true;
  $('#selectCandidatesBtn').disabled = true;
  renderCandidates();
  requestAnimationFrame(fitSource);
}

function fitSource() {
  if (!state.sourceCanvas) return;
  const stage = $('#sourceStage');
  const width = Math.max(180, stage.clientWidth - 64);
  const height = Math.max(140, stage.clientHeight - 64);
  const scale = Math.min(width / state.sourceCanvas.width, height / state.sourceCanvas.height, 1.5);
  state.sourceFitScale = scale;
  state.sourceScale = scale;
  applySourceTransform();
}

function applySourceTransform() {
  if (!state.sourceCanvas) return;
  const wrap = $('#sourceCanvasWrap');
  wrap.style.width = `${state.sourceCanvas.width * state.sourceScale}px`;
  wrap.style.height = `${state.sourceCanvas.height * state.sourceScale}px`;
  $('#sourceZoomLabel').textContent = `${Math.round(state.sourceScale * 100)}%`;
  drawSelectionOverlay();
}

function sourcePoint(event) {
  const rect = $('#selectionCanvas').getBoundingClientRect();
  return {
    x: clamp((event.clientX - rect.left) / rect.width * state.sourceCanvas.width, 0, state.sourceCanvas.width),
    y: clamp((event.clientY - rect.top) / rect.height * state.sourceCanvas.height, 0, state.sourceCanvas.height),
  };
}

function setSegmentTool(tool) {
  state.segmentTool = tool;
  $$('[data-segment-tool]').forEach((button) => button.classList.toggle('active', button.dataset.segmentTool === tool));
  $('#sourceStage').classList.toggle('interacting', tool !== 'auto' && Boolean(state.sourceCanvas));
  $('#sourceCanvas').style.pointerEvents = 'none';
  $('#selectionCanvas').style.pointerEvents = tool === 'auto' ? 'none' : 'auto';
  $('#selectionCanvas').style.cursor = tool === 'rect' ? 'crosshair' : 'crosshair';
  $('#manualHint')?.remove();
  if (tool !== 'auto') {
    toast(tool === 'rect' ? '在原图上拖动矩形框选目标，可连续框选多个区域。' : '按住鼠标沿目标绘制套索，松开自动闭合；可连续绘制多个区域。');
  }
}

function drawSelectionOverlay() {
  if (!state.sourceCanvas) return;
  const canvas = $('#selectionCanvas');
  const ctx = selectionCtx;
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  const scale = canvas.width / Math.max(1, canvas.getBoundingClientRect().width);
  ctx.lineWidth = Math.max(1, 1.5 * scale);
  ctx.strokeStyle = '#77d7ba';
  ctx.fillStyle = 'rgba(80, 205, 164, .14)';
  ctx.setLineDash([6 * scale, 4 * scale]);
  const drawRegion = (region, active = false) => {
    ctx.beginPath();
    if (region.tool === 'rect') ctx.rect(region.bounds.x, region.bounds.y, region.bounds.width, region.bounds.height);
    else if (region.points?.length) {
      ctx.moveTo(region.points[0].x, region.points[0].y);
      region.points.slice(1).forEach((point) => ctx.lineTo(point.x, point.y));
      ctx.closePath();
    }
    ctx.fill();
    ctx.strokeStyle = active ? '#f3c96f' : '#77d7ba';
    ctx.stroke();
  };
  state.manualRegions.forEach((region) => drawRegion(region));
  if (state.activePointer?.region) drawRegion(state.activePointer.region, true);

  if (state.candidates.length && state.segmentResult) {
    ctx.setLineDash([]);
    ctx.lineWidth = Math.max(1, scale);
    state.candidates.forEach((candidate) => {
      if (!candidate.selected) return;
      ctx.strokeStyle = 'rgba(231,184,92,.8)';
      ctx.strokeRect(candidate.x + .5, candidate.y + .5, candidate.width - 1, candidate.height - 1);
      const labelSize = Math.max(9, 11 * scale);
      ctx.font = `600 ${labelSize}px sans-serif`;
      const text = String(candidate.index);
      const textWidth = ctx.measureText(text).width;
      const tagHeight = labelSize + 4;
      const tagY = candidate.y - tagHeight < 0 ? candidate.y : candidate.y - tagHeight;
      ctx.fillStyle = 'rgba(20,29,24,.88)';
      ctx.fillRect(candidate.x, tagY, textWidth + 8, tagHeight);
      ctx.fillStyle = '#f0c66f';
      ctx.fillText(text, candidate.x + 4, tagY + labelSize + 1);
    });
  }
}

function bindSourcePointer() {
  const canvas = $('#selectionCanvas');
  canvas.addEventListener('pointerdown', (event) => {
    if (!state.sourceCanvas || state.segmentTool === 'auto' || event.button !== 0) return;
    event.preventDefault();
    canvas.setPointerCapture(event.pointerId);
    const point = sourcePoint(event);
    const region = state.segmentTool === 'rect'
      ? { tool: 'rect', start: point, bounds: { x: point.x, y: point.y, width: 0, height: 0 } }
      : { tool: 'lasso', points: [point] };
    state.activePointer = { pointerId: event.pointerId, region };
    drawSelectionOverlay();
  });
  canvas.addEventListener('pointermove', (event) => {
    const active = state.activePointer;
    if (!active || active.pointerId !== event.pointerId) return;
    const point = sourcePoint(event);
    const region = active.region;
    if (region.tool === 'rect') {
      region.bounds = {
        x: Math.min(region.start.x, point.x),
        y: Math.min(region.start.y, point.y),
        width: Math.abs(point.x - region.start.x),
        height: Math.abs(point.y - region.start.y),
      };
    } else {
      const last = region.points[region.points.length - 1];
      if (Math.hypot(point.x - last.x, point.y - last.y) >= Math.max(1, state.sourceCanvas.width / 700)) region.points.push(point);
    }
    drawSelectionOverlay();
  });
  const finish = (event) => {
    const active = state.activePointer;
    if (!active || active.pointerId !== event.pointerId) return;
    const region = active.region;
    state.activePointer = null;
    if (region.tool === 'rect') {
      if (region.bounds.width >= 3 && region.bounds.height >= 3) state.manualRegions.push(region);
    } else if (region.points.length >= 3) {
      const first = region.points[0];
      const last = region.points[region.points.length - 1];
      if (Math.hypot(first.x - last.x, first.y - last.y) > 2) region.points.push(first);
      const xs = region.points.map((p) => p.x);
      const ys = region.points.map((p) => p.y);
      region.bounds = { x: Math.min(...xs), y: Math.min(...ys), width: Math.max(...xs) - Math.min(...xs), height: Math.max(...ys) - Math.min(...ys) };
      if (region.bounds.width >= 3 && region.bounds.height >= 3) state.manualRegions.push(region);
    }
    $('#undoSelectionBtn').disabled = !state.manualRegions.length;
    $('#extractManualBtn').disabled = !state.manualRegions.length;
    drawSelectionOverlay();
  };
  canvas.addEventListener('pointerup', finish);
  canvas.addEventListener('pointercancel', finish);
}

async function runSegmentation({ silent = false } = {}) {
  if (!state.sourceCanvas || state.busy) return;
  state.busy = true;
  if (!silent) setLoading(true, '正在识别连通区域', '估计背景色并分析像素，请稍候…');
  await nextTick();
  try {
    const result = await segmentImage(state.sourceCanvas, state.segmentSettings);
    state.segmentResult = result;
    state.candidates = result.candidates;
    if (result.mode === 'color' && state.segmentSettings.backgroundMode === 'auto') {
      state.segmentSettings.backgroundColor = result.backgroundHex;
      syncSegmentSettings();
    }
    renderCandidates();
    drawSelectionOverlay();
    if (!silent) toast(`识别到 ${result.candidates.length} 个候选区域；请在下方排除整块背景或粘连区域。`, result.candidates.length ? 'success' : 'error');
    $('#previewBadge').hidden = false;
    $('#previewBadge').textContent = `背景：${result.mode === 'transparent' ? '透明通道' : '颜色距离'} · ${result.candidates.length} 个候选`;
  } catch (error) {
    toast(error.message, 'error');
  } finally {
    state.busy = false;
    setLoading(false);
  }
}

function renderCandidates() {
  const strip = $('#candidateStrip');
  clearElement(strip);
  const candidates = state.candidates;
  const selected = candidates.filter((candidate) => candidate.selected).length;
  if (!candidates.length) {
    strip.append(el('span', 'candidate-placeholder', state.sourceCanvas ? '未找到符合面积阈值的区域。可降低最小面积、提高容差，或使用矩形/套索手动补选。' : '上传图片后调整参数并开始识别。'));
  }
  $('#candidateSummary').textContent = candidates.length
    ? `${selected} / ${candidates.length} 个已选 · 点击候选可保留或排除`
    : state.sourceCanvas ? '暂无候选，尝试调整参数或手动框选' : '上传图片后调整参数并开始识别';
  $('#importCandidatesBtn').disabled = !selected;
  $('#selectCandidatesBtn').disabled = !candidates.length;
  $('#selectCandidatesBtn').textContent = selected === candidates.length && candidates.length ? '全部排除' : '全选结果';
  for (const candidate of candidates) {
    const card = el('div', `candidate-card${candidate.selected ? ' selected' : ''}`);
    card.title = `区域 ${candidate.index} · ${candidate.width} × ${candidate.height} · 点击${candidate.selected ? '排除' : '保留'}`;
    const thumb = el('div', 'candidate-thumb');
    const img = document.createElement('img');
    img.src = candidate.canvas.toDataURL('image/png');
    img.alt = `候选 ${candidate.index}`;
    thumb.append(img);
    const label = el('div', 'candidate-label');
    label.append(el('span', '', `#${candidate.index} ${candidate.width}×${candidate.height}`));
    label.append(el('span', 'candidate-check', candidate.selected ? '✓' : '×'));
    card.append(thumb, label);
    card.addEventListener('click', () => {
      candidate.selected = !candidate.selected;
      renderCandidates();
      drawSelectionOverlay();
    });
    strip.append(card);
  }
}

async function importCandidates(candidates, { manual = false } = {}) {
  const chosen = candidates.filter((candidate) => candidate.selected !== false);
  if (!chosen.length || state.busy) return;
  state.busy = true;
  setLoading(true, '正在素材入库', '裁切透明边缘、提取颜色与轮廓特征…');
  await nextTick();
  try {
    const assets = [];
    for (let index = 0; index < chosen.length; index++) {
      const candidate = chosen[index];
      const dataUrl = candidate.canvas.toDataURL('image/png');
      const features = extractFeatures(imageDataFromCanvas(candidate.canvas));
      const asset = {
        id: uid('asset'),
        name: `素材_${String(state.assets.length + index + 1).padStart(3, '0')}`,
        dataUrl,
        width: candidate.canvas.width,
        height: candidate.canvas.height,
        sourceX: Math.round(candidate.x),
        sourceY: Math.round(candidate.y),
        sourceName: state.sourceName,
        categoryId: null,
        adjustments: { ...DEFAULT_ADJUSTMENTS },
        features,
        manual: Boolean(manual || candidate.manual),
        createdAt: Date.now() + index,
      };
      assets.push(asset);
      state.images.set(asset.id, await loadImage(dataUrl));
      state.rendered.set(asset.id, { key: JSON.stringify(asset.adjustments), canvas: candidate.canvas });
    }
    state.assets.push(...assets);
    state.selectedAssetIds = new Set(assets.map((asset) => asset.id));
    state.activeAssetId = assets[0].id;
    await saveAssets(assets);
    markDirty();
    state.activeCategory = 'all';
    renderAllLibrary();
    if (manual) {
      state.manualRegions = [];
      $('#undoSelectionBtn').disabled = true;
      $('#extractManualBtn').disabled = true;
      drawSelectionOverlay();
    }
    toast(`已将 ${assets.length} 个素材放入未分类。可使用“按相似度分组”或拖动分类整理。`, 'success');
  } catch (error) {
    console.error(error);
    toast(`入库失败：${error.message}`, 'error');
  } finally {
    state.busy = false;
    setLoading(false);
  }
}

function extractManual() {
  if (!state.manualRegions.length) return;
  const candidates = extractManualRegions(state.sourceCanvas, state.manualRegions, state.segmentSettings);
  if (!candidates.length) {
    toast('选区内没有符合条件的可见像素。请降低容差，或关闭“手动提取去除背景色”。', 'error');
    return;
  }
  importCandidates(candidates, { manual: true });
}

function syncSegmentSettings() {
  $('#toleranceRange').value = state.segmentSettings.tolerance;
  $('#toleranceValue').textContent = state.segmentSettings.tolerance;
  $('#minAreaInput').value = state.segmentSettings.minArea;
  $('#paddingInput').value = state.segmentSettings.padding;
  $('#gapInput').value = state.segmentSettings.gap;
  $('#backgroundColorInput').value = state.segmentSettings.backgroundColor;
  $('#backgroundModeSelect').value = state.segmentSettings.backgroundMode;
  $('#manualRemoveBackgroundInput').checked = state.segmentSettings.manualRemoveBackground;
}

function renderSegmentSettings(container) {
  const details = document.createElement('details');
  details.className = 'inspector-section segment-settings';
  details.style.marginTop = '16px';
  details.style.borderTop = '1px solid var(--line-soft)';
  details.style.paddingTop = '13px';
  const summary = document.createElement('summary');
  summary.textContent = '分割与背景参数';
  details.append(summary);

  const mode = document.createElement('select');
  mode.id = 'backgroundModeSelect';
  mode.append(new Option('自动：透明通道 / 边缘颜色', 'auto'));
  mode.append(new Option('按背景色剔除', 'color'));
  mode.append(new Option('仅使用透明通道', 'transparent'));
  mode.value = state.segmentSettings.backgroundMode;
  const modeRow = el('div', 'form-row');
  modeRow.append(el('label', '', '背景模式'), mode);
  const color = document.createElement('input');
  color.type = 'color';
  color.id = 'backgroundColorInput';
  color.value = state.segmentSettings.backgroundColor;
  const colorRow = el('div', 'form-row');
  colorRow.append(el('label', '', '背景颜色'), color);
  const tolerance = document.createElement('input');
  tolerance.type = 'range';
  tolerance.id = 'toleranceRange';
  tolerance.min = 0;
  tolerance.max = 140;
  tolerance.value = state.segmentSettings.tolerance;
  const toleranceOutput = el('output', '', String(state.segmentSettings.tolerance));
  toleranceOutput.id = 'toleranceValue';
  const toleranceWrap = el('div', 'range-field');
  toleranceWrap.append(tolerance, toleranceOutput);
  const toleranceRow = el('div', 'form-row');
  toleranceRow.append(el('label', '', '颜色容差'), toleranceWrap);
  const minArea = numberField('最小面积', state.segmentSettings.minArea, 1, 100000, (value) => {
    state.segmentSettings.minArea = Math.round(value);
  });
  minArea.input.id = 'minAreaInput';
  const padding = numberField('裁切留边', state.segmentSettings.padding, 0, 30, (value) => {
    state.segmentSettings.padding = Math.round(value);
  });
  padding.input.id = 'paddingInput';
  const gap = numberField('连接间隙', state.segmentSettings.gap, 0, 4, (value) => {
    state.segmentSettings.gap = Math.round(value);
  });
  gap.input.id = 'gapInput';
  const manual = checkbox('手动提取也去除背景', state.segmentSettings.manualRemoveBackground, (checked) => {
    state.segmentSettings.manualRemoveBackground = checked;
  });
  manual.input.id = 'manualRemoveBackgroundInput';
  const hint = el('p', 'muted', '连接间隙可桥接 1–4 px 断点，但可能使相邻物体粘连；复杂图片请手动补选。');
  hint.style.cssText = 'font-size:10px;line-height:1.7;margin:10px 0 0;';
  details.append(modeRow, colorRow, toleranceRow, minArea.row, padding.row, gap.row, manual.label, hint);

  const apply = el('button', 'btn small primary', '应用并重新识别');
  apply.style.width = '100%';
  apply.style.marginTop = '12px';
  apply.addEventListener('click', () => runSegmentation());
  details.append(apply);

  mode.addEventListener('change', () => { state.segmentSettings.backgroundMode = mode.value; });
  color.addEventListener('input', () => { state.segmentSettings.backgroundColor = color.value; });
  tolerance.addEventListener('input', () => {
    state.segmentSettings.tolerance = Number(tolerance.value);
    toleranceOutput.textContent = tolerance.value;
  });
  const parent = container || $('#inspectorContent');
  parent.append(details);
  syncSegmentSettings();
}

async function handleImageFile(file) {
  if (!file) return;
  if (!file.type.startsWith('image/') && !/\.(png|jpe?g|webp|gif)$/i.test(file.name)) {
    toast('请选择 PNG、JPEG、WebP 或 GIF 图片。', 'error');
    return;
  }
  if (file.size > 30 * 1024 * 1024) {
    toast('图片超过 30 MB，请先压缩或缩小后再试。', 'error');
    return;
  }
  setLoading(true, '正在打开整图', '大图会等比缩放到最长边 4096 px，避免浏览器内存溢出。');
  try {
    const dataUrl = await new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = () => reject(new Error('读取文件失败。'));
      reader.readAsDataURL(file);
    });
    const image = await loadImage(dataUrl);
    const canvas = canvasFromSource(image, 4096);
    setSourceCanvas(canvas, file.name, dataUrl);
    state.segmentSettings.backgroundColor = suggestBackgroundColor(canvas);
    syncSegmentSettings();
    await saveSource({ name: file.name, dataUrl, width: canvas.width, height: canvas.height }).catch(() => {});
    toast(`已打开 ${file.name}（${canvas.width} × ${canvas.height}），点击“开始识别”。`, 'success');
    setTimeout(() => runSegmentation(), 100);
  } catch (error) {
    toast(error.message, 'error');
  } finally {
    setLoading(false);
  }
}

async function loadSampleImage() {
  const canvas = createCanvas(960, 640);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#dce7dc';
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  // A road, detached from most props.
  ctx.fillStyle = '#b8aa8d';
  ctx.beginPath();
  ctx.moveTo(360, 640); ctx.lineTo(600, 640); ctx.lineTo(530, 340); ctx.lineTo(465, 340); ctx.closePath(); ctx.fill();
  ctx.strokeStyle = '#d5c8a8'; ctx.lineWidth = 4; ctx.setLineDash([18, 20]);
  ctx.beginPath(); ctx.moveTo(485, 630); ctx.lineTo(497, 350); ctx.stroke(); ctx.setLineDash([]);

  function house(x, y, scale = 1) {
    ctx.save(); ctx.translate(x, y); ctx.scale(scale, scale);
    ctx.fillStyle = '#8c6848'; ctx.fillRect(0, 44, 140, 100);
    ctx.fillStyle = '#6f4438'; ctx.beginPath(); ctx.moveTo(-14, 50); ctx.lineTo(70, -10); ctx.lineTo(154, 50); ctx.closePath(); ctx.fill();
    ctx.fillStyle = '#49382c'; ctx.fillRect(56, 88, 32, 56);
    ctx.fillStyle = '#8fb8bd'; ctx.fillRect(18, 70, 27, 28); ctx.fillRect(98, 70, 27, 28);
    ctx.strokeStyle = '#e0c694'; ctx.lineWidth = 4; ctx.strokeRect(18, 70, 27, 28); ctx.strokeRect(98, 70, 27, 28);
    ctx.restore();
  }
  function tree(x, y, scale = 1) {
    ctx.save(); ctx.translate(x, y); ctx.scale(scale, scale);
    ctx.fillStyle = '#72543b'; ctx.fillRect(29, 78, 18, 50);
    ctx.fillStyle = '#386a4c'; ctx.beginPath(); ctx.moveTo(38, 0); ctx.lineTo(76, 55); ctx.lineTo(60, 55); ctx.lineTo(88, 94); ctx.lineTo(-12, 94); ctx.lineTo(16, 55); ctx.lineTo(0, 55); ctx.closePath(); ctx.fill();
    ctx.fillStyle = '#4f8560'; ctx.beginPath(); ctx.moveTo(38, 8); ctx.lineTo(57, 48); ctx.lineTo(42, 45); ctx.lineTo(58, 72); ctx.lineTo(19, 72); ctx.closePath(); ctx.fill();
    ctx.restore();
  }
  function rock(x, y, scale = 1) {
    ctx.save(); ctx.translate(x, y); ctx.scale(scale, scale);
    ctx.fillStyle = '#77827b'; ctx.beginPath(); ctx.moveTo(3, 38); ctx.lineTo(17, 10); ctx.lineTo(44, 2); ctx.lineTo(67, 20); ctx.lineTo(72, 42); ctx.closePath(); ctx.fill();
    ctx.fillStyle = '#96a198'; ctx.beginPath(); ctx.moveTo(17, 10); ctx.lineTo(44, 2); ctx.lineTo(55, 18); ctx.lineTo(29, 25); ctx.closePath(); ctx.fill();
    ctx.restore();
  }
  house(90, 310, 1.05);
  house(690, 350, .8);
  tree(75, 120, 1);
  tree(235, 180, .72);
  tree(710, 125, 1.1);
  tree(835, 240, .66);
  rock(280, 495, .9);
  rock(650, 520, .65);
  rock(810, 500, 1.1);
  // Flowers are small but intentionally above default threshold.
  ctx.fillStyle = '#d3a64d';
  for (const [x, y] of [[315, 570], [340, 550], [640, 600], [680, 580], [250, 590]]) {
    ctx.beginPath(); ctx.arc(x, y, 7, 0, Math.PI * 2); ctx.fill();
  }
  setSourceCanvas(canvas, '示例_村庄地图.png', canvas.toDataURL('image/png'));
  state.segmentSettings.backgroundColor = '#dce7dc';
  state.segmentSettings.tolerance = 30;
  syncSegmentSettings();
  await saveSource({ name: state.sourceName, dataUrl: state.sourceDataUrl, width: canvas.width, height: canvas.height }).catch(() => {});
  await runSegmentation();
}

// ---- Grouping and export ----
async function autoGroupAssets() {
  if (state.assets.length < 2) {
    toast('至少需要 2 个素材才能按外观相似度分组。', 'error');
    return;
  }
  const uncategorized = state.assets.filter((asset) => !asset.categoryId);
  const regroupAll = uncategorized.length < 2;
  const assets = regroupAll ? state.assets : uncategorized;
  if (regroupAll) {
    const confirmed = await confirmDialog({
      title: '重新整理全部素材？',
      message: uncategorized.length
        ? '未分类素材不足 2 个。继续会重新整理全部素材，并替换现有自动/人工分类关系，分类名称不会保留。若只想整理未分类素材，请至少保留 2 个未分类素材。建议先导出工程备份。'
        : '所有素材都已有分类。继续会按外观相似度重新建立分类并覆盖现有分类关系，分类名称不会保留。建议先导出工程备份。',
      confirmText: '重新分组', danger: true,
    });
    if (!confirmed) return;
  } else if (state.categories.length && !await confirmDialog({
    title: '建立相似分组？',
    message: `将为${uncategorized.length}个未分类素材建立“相似组”，已有分类中的素材不参与。分组只比较轮廓、颜色、宽高比，不识别房屋、树木等语义，之后可随时手动调整。`,
    confirmText: '开始分组',
  })) return;
  setLoading(true, '正在计算外观相似度', `分析 ${assets.length} 个素材的轮廓与颜色…`);
  await nextTick();
  try {
    for (const asset of assets) {
      if (!asset.features) {
        const image = await ensureAssetImage(asset);
        const canvas = canvasFromSource(image, 160);
        asset.features = extractFeatures(imageDataFromCanvas(canvas));
      }
    }
    const groups = groupBySimilarity(assets, 0.29);
    const palette = ['#74c7ad', '#e7b85c', '#82a9d8', '#c58bbd', '#d58b70', '#9fb86b', '#8c9bd4'];
    const created = [];
    let multiIndex = 0;
    if (regroupAll) {
      assets.forEach((asset) => { asset.categoryId = null; });
      state.categories = [];
    }
    for (let index = 0; index < groups.length; index++) {
      const group = groups[index];
      if (group.assets.length < 2) continue;
      const category = await createCategory({
        name: `相似组 ${String.fromCharCode(65 + multiIndex % 26)}${multiIndex >= 26 ? Math.floor(multiIndex / 26) : ''}`,
        color: palette[multiIndex % palette.length],
        assets: group.assets,
        persist: false,
      });
      created.push(category);
      multiIndex++;
    }
    const changed = groups.flatMap((group) => group.assets);
    await saveAssets(changed);
    markDirty();
    state.activeCategory = 'all';
    renderAllLibrary();
    toast(`建立了 ${created.length} 个包含多个素材的相似组；${groups.filter((g) => g.assets.length === 1).length} 个独有外观仍保留未分类。请重命名并纠正。`, 'success');
  } finally {
    setLoading(false);
  }
}

async function exportAssets(assets) {
  if (!assets?.length) {
    toast('请先选择或分类素材。', 'error');
    return;
  }
  setLoading(true, '正在导出素材', `生成 ${assets.length} 张已调色/变形的透明 PNG…`);
  await nextTick();
  try {
    const files = [];
    const usedNames = new Map();
    const manifest = {
      format: `${PROJECT_FORMAT}-sprites`,
      version: PROJECT_VERSION,
      exportedAt: new Date().toISOString(),
      note: '素材已应用非破坏性调整；坐标来源为当前打开的原图。分类名称由用户维护，不代表语义识别结果。',
      categories: state.categories.map(({ id, name, color }) => ({ id, name, color })),
      sprites: [],
    };
    for (const asset of assets) {
      const canvas = await getRenderedAsset(asset);
      const base = sanitizeFilename(asset.name, asset.id);
      const count = (usedNames.get(base) || 0) + 1;
      usedNames.set(base, count);
      const filename = `sprites/${base}${count > 1 ? `_${count}` : ''}.png`;
      const blob = await canvasToBlob(canvas);
      files.push({ name: filename, content: blob });
      manifest.sprites.push({
        id: asset.id,
        name: asset.name,
        file: filename,
        categoryId: asset.categoryId,
        category: categoryById(asset.categoryId)?.name || '未分类',
        width: canvas.width,
        height: canvas.height,
        source: {
          image: asset.sourceName || state.sourceName || null,
          x: asset.sourceX,
          y: asset.sourceY,
          cropWidth: asset.width,
          cropHeight: asset.height,
        },
        adjustments: normalizeAdjustments(asset.adjustments),
        manual: Boolean(asset.manual),
      });
    }
    files.push({ name: 'manifest.json', content: JSON.stringify(manifest, null, 2) });
    if (assets.length === 1) {
      downloadBlob(files[0].content, `${sanitizeFilename(assets[0].name)}.png`);
      downloadText(JSON.stringify(manifest.sprites[0], null, 2), `${sanitizeFilename(assets[0].name)}.json`);
    } else {
      const zip = await createZip(files);
      downloadBlob(zip, `素材库_${assets.length}个_${timestamp()}.zip`);
    }
    toast(`已导出 ${assets.length} 个素材${assets.length > 1 ? ' ZIP（含 manifest.json）' : ' PNG 与 JSON'}。`, 'success');
  } catch (error) {
    toast(`导出失败：${error.message}`, 'error');
  } finally {
    setLoading(false);
  }
}

async function exportScenePng() {
  if (!state.scene.items.some((item) => item.visible && state.assets.some((asset) => asset.id === item.assetId))) {
    toast('画布中还没有可见素材，请先从左侧添加。', 'error');
    return;
  }
  setLoading(true, '正在导出组装图', `${state.scene.width} × ${state.scene.height} px`);
  await nextTick();
  try {
    const canvas = createCanvas(state.scene.width, state.scene.height);
    const ctx = canvas.getContext('2d');
    const renderItems = [];
    for (const item of state.scene.items) {
      if (!item.visible) continue;
      const asset = state.assets.find((entry) => entry.id === item.assetId);
      if (!asset) continue;
      renderItems.push({ item, source: await getRenderedAsset(asset) });
    }
    renderScene(ctx, state.scene, renderItems, { selectedItemId: null, showSelection: false, zoom: 1, exportMode: true });
    const blob = await canvasToBlob(canvas);
    downloadBlob(blob, `组装图_${state.scene.width}x${state.scene.height}_${timestamp()}.png`);
    const layout = buildSceneManifest();
    downloadText(JSON.stringify(layout, null, 2), `组装图_${timestamp()}.json`);
    toast('已导出画布 PNG 与组装布局 JSON；如需继续编辑，请另外“导出工程”。', 'success');
  } catch (error) {
    toast(`导出失败：${error.message}`, 'error');
  } finally {
    setLoading(false);
  }
}

function buildSceneManifest() {
  return {
    format: `${PROJECT_FORMAT}-layout`,
    version: PROJECT_VERSION,
    exportedAt: new Date().toISOString(),
    canvas: {
      width: state.scene.width,
      height: state.scene.height,
      background: state.scene.background,
      backgroundMode: state.scene.backgroundMode,
      coordinate: '原点在画布左上角；x/y 为素材变换后包围盒中心；scale 相对当前素材原型（已含素材自身缩放）；rotation 为角度。',
    },
    sprites: state.scene.items.map((item, index) => {
      const asset = state.assets.find((entry) => entry.id === item.assetId);
      return {
        id: item.id,
        zIndex: index,
        assetId: item.assetId,
        name: asset?.name || null,
        image: asset ? `${sanitizeFilename(asset.name, asset.id)}.png` : null,
        x: item.x,
        y: item.y,
        scale: item.scale,
        rotation: item.rotation,
        opacity: item.opacity,
        visible: item.visible,
        category: categoryById(asset?.categoryId)?.name || '未分类',
      };
    }),
  };
}

async function exportProject() {
  setLoading(true, '正在打包工程', '内嵌全部素材与原图，生成可再次导入的 JSON…');
  await nextTick();
  try {
    const project = {
      format: PROJECT_FORMAT,
      version: PROJECT_VERSION,
      app: 'f2/tools/sprite-workbench',
      exportedAt: new Date().toISOString(),
      categories: state.categories,
      assets: state.assets,
      scene: state.scene,
      source: state.sourceCanvas ? { name: state.sourceName, dataUrl: state.sourceDataUrl } : null,
      segmentSettings: state.segmentSettings,
    };
    const text = JSON.stringify(project);
    const bytes = new Blob([text]).size;
    downloadText(text, `素材工坊工程_${timestamp()}.json`);
    toast(`工程已导出（${(bytes / 1024 / 1024).toFixed(1)} MB），包含素材、分类、画布和原图。`, 'success');
  } catch (error) {
    toast(`工程导出失败：${error.message}`, 'error');
  } finally {
    setLoading(false);
  }
}

async function importProjectFile(file) {
  if (!file) return;
  if (file.size > 150 * 1024 * 1024) {
    toast('工程文件超过 150 MB，请确认选择的是本工具导出的 JSON。', 'error');
    return;
  }
  setLoading(true, '正在导入工程', '校验数据并恢复素材、分类和画布…');
  try {
    const project = JSON.parse(await file.text());
    if (project.format !== PROJECT_FORMAT || project.version > PROJECT_VERSION) throw new Error('不是兼容的素材工坊工程文件，或工程版本更新。');
    if (!Array.isArray(project.assets) || !Array.isArray(project.scene?.items)) throw new Error('工程缺少 assets 或 scene.items 数据。');
    const confirmed = await confirmDialog({
      title: '导入并替换当前工作区？',
      message: `工程包含 ${project.assets.length} 个素材、${project.scene.items.length} 个画布实例。当前浏览器中的工作区会被替换，建议先导出当前工程备份。`,
      confirmText: '替换并导入', danger: true,
    });
    if (!confirmed) return;
    const assets = project.assets.filter((asset) => asset && typeof asset.id === 'string' && typeof asset.dataUrl === 'string');
    const ids = new Set(assets.map((asset) => asset.id));
    assets.forEach((asset) => {
      asset.name = String(asset.name || '未命名素材').slice(0, 60);
      asset.adjustments = normalizeAdjustments(asset.adjustments);
      asset.categoryId = typeof asset.categoryId === 'string' ? asset.categoryId : null;
      asset.features = normalizeStoredFeatures(asset.features);
    });
    const categories = Array.isArray(project.categories) ? project.categories.filter((c) => c && c.id) : [];
    const categoryIds = new Set(categories.map((c) => c.id));
    assets.forEach((asset) => { if (!categoryIds.has(asset.categoryId)) asset.categoryId = null; });
    const scene = {
      width: clamp(Number(project.scene.width) || 1280, 64, 8192),
      height: clamp(Number(project.scene.height) || 720, 64, 8192),
      background: /^#[0-9a-f]{6}$/i.test(project.scene.background) ? project.scene.background : '#17211b',
      backgroundMode: project.scene.backgroundMode === 'transparent' ? 'transparent' : 'color',
      grid: project.scene.grid !== false,
      items: project.scene.items.filter((item) => item && ids.has(item.assetId)).map((item) => ({
        id: uid('item'),
        assetId: item.assetId,
        x: Number(item.x) || 0,
        y: Number(item.y) || 0,
        scale: clamp(Number(item.scale) || 1, 0.01, 16),
        rotation: Number(item.rotation) || 0,
        opacity: clamp(Number(item.opacity ?? 1), 0.05, 1),
        visible: item.visible !== false,
      })),
    };
    state.images.clear();
    state.rendered.clear();
    state.assets = assets;
    state.categories = categories;
    state.scene = scene;
    state.activeCategory = 'all';
    state.selectedAssetIds.clear();
    state.activeAssetId = null;
    state.selectedItemId = null;
    state.segmentSettings = { ...SEGMENT_DEFAULTS, ...(project.segmentSettings || {}) };
    if (project.source?.dataUrl) {
      const image = await loadImage(project.source.dataUrl);
      const canvas = canvasFromSource(image, 4096);
      setSourceCanvas(canvas, project.source.name || file.name, project.source.dataUrl);
    } else {
      state.sourceCanvas = null;
      state.sourceDataUrl = '';
      $('#sourceEmpty').hidden = false;
      $('#sourceCanvasWrap').hidden = true;
      $('#sourceZoom').hidden = true;
    }
    await replaceProjectRecords(assets, {
      categories, scene, segmentSettings: state.segmentSettings,
    }, project.source?.dataUrl ? { name: project.source.name, dataUrl: project.source.dataUrl } : null);
    resetHistory();
    syncSegmentSettings();
    renderAllLibrary();
    switchView('assemble');
    await refreshScene(true);
    toast(`工程已恢复：${assets.length} 个素材，${scene.items.length} 个画布实例。`, 'success');
  } catch (error) {
    console.error(error);
    toast(`导入工程失败：${error.message}`, 'error');
  } finally {
    setLoading(false);
  }
}

function timestamp() {
  return new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
}

// ---- Persistence / boot ----
async function persistWorkspace() {
  if (!state.storageAvailable) return;
  try {
    await saveWorkspace({
      categories: state.categories,
      scene: state.scene,
      segmentSettings: state.segmentSettings,
    });
    $('#saveStatus').textContent = '已自动保存';
    $('#saveStatus').className = 'save-status saved';
  } catch (error) {
    console.warn('自动保存失败', error);
    $('#saveStatus').textContent = '自动保存不可用，请导出工程';
    state.storageAvailable = false;
  }
}

async function restoreWorkspace() {
  try {
    const [assets, workspace, source] = await Promise.all([getAllAssets(), loadWorkspace(), loadSource()]);
    state.assets = assets.map((asset) => ({ ...asset, adjustments: normalizeAdjustments(asset.adjustments), features: normalizeStoredFeatures(asset.features) }));
    state.categories = workspace?.categories || [];
    if (workspace?.scene) state.scene = { ...state.scene, ...workspace.scene };
    state.scene.items = (state.scene.items || []).filter((item) => state.assets.some((asset) => asset.id === item.assetId));
    state.segmentSettings = { ...SEGMENT_DEFAULTS, ...(workspace?.segmentSettings || {}) };
    if (source?.dataUrl) {
      try {
        const image = await loadImage(source.dataUrl);
        const canvas = canvasFromSource(image, 4096);
        setSourceCanvas(canvas, source.name || '恢复的原图', source.dataUrl);
        $('#candidateSummary').textContent = '已恢复原图；点击“开始识别”重新生成候选，已入库素材不受影响。';
      } catch {
        console.warn('原图缓存无法恢复');
      }
    }
    resetHistory();
    syncSegmentSettings();
    renderAllLibrary();
    await refreshScene();
    $('#saveStatus').textContent = '已恢复本地素材';
    $('#saveStatus').className = 'save-status saved';
    if (state.assets.length) toast(`已恢复 ${state.assets.length} 个本地素材。原图与工程可通过“导出 JSON”备份。`);
  } catch (error) {
    console.warn('恢复工作区失败', error);
    state.storageAvailable = false;
    $('#saveStatus').textContent = '本地存储不可用，请及时导出工程';
    toast('浏览器未允许 IndexedDB 存储，刷新后可能丢失数据。请使用“导出 JSON”保存工程。', 'error');
  }
}

function bindEvents() {
  $$('.workflow-step').forEach((button) => button.addEventListener('click', () => switchView(button.dataset.view)));
  $('#imageFileInput').addEventListener('change', (event) => {
    handleImageFile(event.target.files[0]);
    event.target.value = '';
  });
  $('#importImageBtn').addEventListener('click', () => $('#imageFileInput').click());
  $('#emptyUploadBtn').addEventListener('click', () => $('#imageFileInput').click());
  $('#sampleBtn').addEventListener('click', loadSampleImage);
  $('#projectFileInput').addEventListener('change', (event) => {
    importProjectFile(event.target.files[0]);
    event.target.value = '';
  });
  $('#openProjectBtn').addEventListener('click', () => $('#projectFileInput').click());
  $('#exportJsonBtn').addEventListener('click', exportProject);
  $('#exportPngBtn').addEventListener('click', () => {
    if (state.view === 'split') {
      const selected = state.assets.filter((asset) => state.selectedAssetIds.has(asset.id));
      exportAssets(selected.length ? selected : filteredAssets());
    } else {
      exportScenePng();
    }
  });
  $('#quickExportBtn').addEventListener('click', exportScenePng);
  $('#newCategoryBtn').addEventListener('click', async () => {
    const name = await promptDialog({ title: '新建分类', description: '例如：房屋、树木、道路、石头。名称仅用于素材整理。', placeholder: '输入分类名称', confirmText: '创建' });
    if (!name) return;
    const category = await createCategory({ name });
    await persistWorkspace();
    state.activeCategory = category.id;
    renderAllLibrary();
    $(`.category-item[data-category-id="${CSS.escape(category.id)}"]`)?.scrollIntoView({ block: 'nearest' });
    toast(`已创建分类“${name}”，可将素材拖入。`, 'success');
  });
  $('#autoGroupBtn').addEventListener('click', autoGroupAssets);
  $('#searchAssets').addEventListener('input', (event) => { state.search = event.target.value; renderAssetGrid(); });
  $('#selectAllBtn').addEventListener('click', () => {
    const visible = filteredAssets();
    const allSelected = visible.every((asset) => state.selectedAssetIds.has(asset.id));
    if (allSelected) {
      visible.forEach((asset) => state.selectedAssetIds.delete(asset.id));
      state.activeAssetId = null;
    } else {
      visible.forEach((asset) => state.selectedAssetIds.add(asset.id));
      if (!state.selectedAssetIds.has(state.activeAssetId)) state.activeAssetId = visible[0]?.id || null;
    }
    renderAssetGrid();
    renderInspector();
  });
  $('#batchExportBtn').addEventListener('click', () => {
    const selected = state.assets.filter((asset) => state.selectedAssetIds.has(asset.id));
    if (selected.length) exportAssets(selected);
    else exportAssets(filteredAssets());
  });
  $('#runSegmentBtn').addEventListener('click', () => runSegmentation());
  $('#importCandidatesBtn').addEventListener('click', () => importCandidates(state.candidates));
  $('#selectCandidatesBtn').addEventListener('click', () => {
    const allSelected = state.candidates.every((candidate) => candidate.selected);
    state.candidates.forEach((candidate) => { candidate.selected = !allSelected; });
    renderCandidates();
    drawSelectionOverlay();
  });
  $('#extractManualBtn').addEventListener('click', extractManual);
  $('#undoSelectionBtn').addEventListener('click', () => {
    state.manualRegions.pop();
    $('#undoSelectionBtn').disabled = !state.manualRegions.length;
    $('#extractManualBtn').disabled = !state.manualRegions.length;
    drawSelectionOverlay();
  });
  $$('[data-segment-tool]').forEach((button) => button.addEventListener('click', () => setSegmentTool(button.dataset.segmentTool)));
  $('#sourceZoomIn').addEventListener('click', () => { state.sourceScale = clamp(state.sourceScale * 1.2, .05, 8); applySourceTransform(); });
  $('#sourceZoomOut').addEventListener('click', () => { state.sourceScale = clamp(state.sourceScale / 1.2, .05, 8); applySourceTransform(); });
  $('#sourceZoomFit').addEventListener('click', fitSource);
  $('#canvasZoomIn').addEventListener('click', () => { state.canvasScale = clamp(state.canvasScale * 1.2, .05, 4); refreshScene(); });
  $('#canvasZoomOut').addEventListener('click', () => { state.canvasScale = clamp(state.canvasScale / 1.2, .05, 4); refreshScene(); });
  $('#canvasZoomFit').addEventListener('click', fitCanvas);
  $('#fitCanvasBtn').addEventListener('click', fitCanvas);
  $('#canvasSettingsBtn').addEventListener('click', () => { state.inspectorTab = 'scene'; renderInspector(); });
  $('#assetInspectorTab').addEventListener('click', () => { state.inspectorTab = 'asset'; renderInspector(); });
  $('#sceneInspectorTab').addEventListener('click', () => { state.inspectorTab = 'scene'; renderInspector(); });
  $('#addSelectedToCanvasBtn').addEventListener('click', addSelectedAssetsToCanvas);
  $('#undoSceneBtn').addEventListener('click', undoScene);
  $('#duplicateItemBtn').addEventListener('click', duplicateSelectedItem);
  $('#deleteItemBtn').addEventListener('click', deleteSelectedItem);
  $('#confirmDialog').addEventListener('close', () => {
    const event = new CustomEvent('confirm-close', { detail: $('#confirmDialog').returnValue });
    $('#confirmDialog').dispatchEvent(event);
  });

  const stage = $('#assemblyStage');
  stage.addEventListener('dragover', (event) => {
    if (event.dataTransfer.types.includes('application/x-asset-id')) {
      event.preventDefault();
      event.dataTransfer.dropEffect = 'copy';
    }
  });
  stage.addEventListener('drop', async (event) => {
    const assetId = event.dataTransfer.getData('application/x-asset-id');
    if (!assetId) return;
    event.preventDefault();
    const rect = $('#assemblyCanvas').getBoundingClientRect();
    const x = (event.clientX - rect.left) / rect.width * state.scene.width;
    const y = (event.clientY - rect.top) / rect.height * state.scene.height;
    await addAssetToCanvas(assetId, { x, y });
  });

  window.addEventListener('keydown', (event) => {
    const typing = ['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName);
    if (typing || $('dialog[open]')) return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'z') {
      event.preventDefault();
      if (event.shiftKey) redoScene(); else undoScene();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'y') {
      event.preventDefault(); redoScene();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'd') {
      event.preventDefault(); duplicateSelectedItem();
    } else if (event.key === 'Delete' || event.key === 'Backspace') {
      if (state.view === 'assemble' && state.selectedItemId) { event.preventDefault(); deleteSelectedItem(); }
    } else if (event.key.toLowerCase() === 'v' && state.view === 'split') setSegmentTool('auto');
    else if (event.key.toLowerCase() === 'r' && state.view === 'split') setSegmentTool('rect');
    else if (event.key.toLowerCase() === 'l' && state.view === 'split') setSegmentTool('lasso');
    else if (event.key === 'Escape') {
      state.selectedItemId = null;
      state.selectedAssetIds.clear();
      state.activeAssetId = null;
      renderAllLibrary();
      refreshScene();
    }
  });

  document.addEventListener('dragover', (event) => {
    if (event.dataTransfer?.types.includes('Files')) event.preventDefault();
  });
  document.addEventListener('drop', (event) => {
    if (!event.dataTransfer?.files?.length) return;
    if (event.target.closest('.library-panel') || event.target.closest('.inspector-panel')) return;
    event.preventDefault();
    const file = event.dataTransfer.files[0];
    if (/\.json$/i.test(file.name)) importProjectFile(file);
    else handleImageFile(file);
  });
  const flushPendingWrites = () => {
    persistSceneDebounced?.flush();
    for (const [id, asset] of pendingAssetSaves) {
      clearTimeout(adjustmentTimers.get(id));
      saveAsset(asset).then(() => pendingAssetSaves.delete(id)).catch(() => {});
    }
  };
  window.addEventListener('beforeunload', flushPendingWrites);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') flushPendingWrites();
  });
}

function bootAssemblyInteraction() {
  const canvas = $('#assemblyCanvas');
  const toScene = (event) => {
    const rect = canvas.getBoundingClientRect();
    return {
      x: (event.clientX - rect.left) / rect.width * state.scene.width,
      y: (event.clientY - rect.top) / rect.height * state.scene.height,
    };
  };
  const hitTest = (point) => {
    for (let i = state.scene.items.length - 1; i >= 0; i--) {
      const item = state.scene.items[i];
      if (!item.visible) continue;
      const asset = state.assets.find((entry) => entry.id === item.assetId);
      if (!asset) continue;
      const width = (state.rendered.get(asset.id)?.canvas.width || asset.width) * item.scale;
      const height = (state.rendered.get(asset.id)?.canvas.height || asset.height) * item.scale;
      const radians = -item.rotation * Math.PI / 180;
      const dx = point.x - item.x;
      const dy = point.y - item.y;
      const lx = dx * Math.cos(radians) - dy * Math.sin(radians);
      const ly = dx * Math.sin(radians) + dy * Math.cos(radians);
      if (Math.abs(lx) <= width / 2 && Math.abs(ly) <= height / 2) return item;
    }
    return null;
  };
  canvas.addEventListener('pointerdown', async (event) => {
    if (event.button !== 0) return;
    const point = toScene(event);
    const item = hitTest(point);
    if (!item) {
      state.selectedItemId = null;
      refreshSceneUI();
      return;
    }
    state.selectedItemId = item.id;
    state.inspectorTab = 'scene';
    const asset = state.assets.find((entry) => entry.id === item.assetId);
    const rendered = await getRenderedAsset(asset);
    const width = rendered.width * item.scale;
    const height = rendered.height * item.scale;
    const radians = item.rotation * Math.PI / 180;
    const cos = Math.cos(radians);
    const sin = Math.sin(radians);
    const localHandle = { x: 0, y: -height / 2 - 18 / state.canvasScale };
    const handle = {
      x: item.x + localHandle.x * cos - localHandle.y * sin,
      y: item.y + localHandle.x * sin + localHandle.y * cos,
    };
    const handleDistance = Math.hypot(point.x - handle.x, point.y - handle.y);
    const mode = handleDistance <= 14 / state.canvasScale ? 'rotate' : 'move';
    state.sceneInteraction = {
      pointerId: event.pointerId, mode, itemId: item.id,
      startPoint: point, startX: item.x, startY: item.y,
      startRotation: item.rotation,
      startAngle: Math.atan2(point.y - item.y, point.x - item.x) * 180 / Math.PI,
      moved: false,
    };
    canvas.setPointerCapture(event.pointerId);
    refreshSceneUI();
    event.preventDefault();
  });
  canvas.addEventListener('pointermove', (event) => {
    const interaction = state.sceneInteraction;
    const point = toScene(event);
    if (!interaction || interaction.pointerId !== event.pointerId) {
      const hover = hitTest(point);
      canvas.style.cursor = hover ? (event.altKey ? 'copy' : 'move') : 'default';
      return;
    }
    const item = state.scene.items.find((entry) => entry.id === interaction.itemId);
    if (!item) return;
    if (interaction.mode === 'move') {
      let dx = point.x - interaction.startPoint.x;
      let dy = point.y - interaction.startPoint.y;
      if (event.shiftKey && state.scene.grid) {
        dx = Math.round(dx / 8) * 8;
        dy = Math.round(dy / 8) * 8;
      }
      item.x = Math.round((interaction.startX + dx) * 10) / 10;
      item.y = Math.round((interaction.startY + dy) * 10) / 10;
      interaction.moved = true;
      updateSelectionInfo();
      drawScene();
    } else {
      const angle = Math.atan2(point.y - item.y, point.x - item.x) * 180 / Math.PI;
      let rotation = interaction.startRotation + angle - interaction.startAngle;
      if (event.shiftKey) rotation = Math.round(rotation / 15) * 15;
      item.rotation = Math.round(rotation * 10) / 10;
      interaction.moved = true;
      updateSelectionInfo();
      drawScene();
    }
  });
  const finish = (event) => {
    const interaction = state.sceneInteraction;
    if (!interaction || interaction.pointerId !== event.pointerId) return;
    if (interaction.moved) commitSceneChange({ mergeKey: `transform-${interaction.itemId}-${interaction.mode}`, force: true });
    state.sceneInteraction = null;
    renderInspector();
    markDirty();
  };
  canvas.addEventListener('pointerup', finish);
  canvas.addEventListener('pointercancel', finish);
  canvas.addEventListener('dblclick', () => {
    if (state.selectedItemId) {
      state.inspectorTab = 'scene';
      renderInspector();
    }
  });
}

async function boot() {
  persistSceneDebounced = debounce(persistWorkspace, 450);
  bindEvents();
  bindSourcePointer();
  bootAssemblyInteraction();
  renderInspector();
  updateHistoryButtons();
  updateSelectionInfo();
  new ResizeObserver(() => {
    if (state.sourceCanvas && state.view === 'split') fitSource();
  }).observe($('#sourceStage'));
  let firstAssembly = true;
  new ResizeObserver(() => {
    if (state.view === 'assemble' && firstAssembly) {
      firstAssembly = false;
      fitCanvas();
    }
  }).observe($('#assemblyStage'));
  await restoreWorkspace();
  // Useful for deterministic browser smoke tests without exposing a public API.
  window.__spriteWorkbench = {
    getState: () => state,
    runSegmentation,
    exportProject,
    exportScenePng,
    exportAssets,
    refreshScene,
  };
}

boot();
