import { clamp, createCanvas, imageDataFromCanvas, uid } from './image-utils.js';

export const SEGMENT_DEFAULTS = {
  backgroundMode: 'auto',
  backgroundColor: '#ffffff',
  tolerance: 34,
  minArea: 24,
  padding: 2,
  gap: 0,
  manualRemoveBackground: true,
};

function hexToRgb(hex) {
  const value = String(hex).replace('#', '');
  const full = value.length === 3 ? value.split('').map((c) => c + c).join('') : value;
  const number = Number.parseInt(full, 16);
  if (!Number.isFinite(number)) return { r: 255, g: 255, b: 255 };
  return { r: (number >> 16) & 255, g: (number >> 8) & 255, b: number & 255 };
}

function rgbToHex({ r, g, b }) {
  return `#${[r, g, b].map((value) => clamp(Math.round(value), 0, 255).toString(16).padStart(2, '0')).join('')}`;
}

function colorDistance(r, g, b, background) {
  const dr = r - background.r;
  const dg = g - background.g;
  const db = b - background.b;
  return Math.sqrt(dr * dr * 0.85 + dg * dg * 1.1 + db * db * 0.85);
}

function dominantBorderColor(data, width, height) {
  const buckets = new Map();
  const sample = (x, y) => {
    const index = (y * width + x) * 4;
    if (data[index + 3] < 32) return;
    const r = data[index];
    const g = data[index + 1];
    const b = data[index + 2];
    const key = `${r >> 4},${g >> 4},${b >> 4}`;
    const bucket = buckets.get(key);
    if (bucket) {
      bucket.count++;
      bucket.r += r;
      bucket.g += g;
      bucket.b += b;
    } else {
      buckets.set(key, { count: 1, r, g, b });
    }
  };
  for (let x = 0; x < width; x++) {
    sample(x, 0);
    if (height > 1) sample(x, height - 1);
  }
  for (let y = 1; y < height - 1; y++) {
    sample(0, y);
    if (width > 1) sample(width - 1, y);
  }
  let best = null;
  for (const bucket of buckets.values()) {
    if (!best || bucket.count > best.count) best = bucket;
  }
  if (!best) return { r: 255, g: 255, b: 255 };
  return {
    r: Math.round(best.r / best.count),
    g: Math.round(best.g / best.count),
    b: Math.round(best.b / best.count),
  };
}

function borderTransparentRatio(data, width, height) {
  let total = 0;
  let transparent = 0;
  const sample = (x, y) => {
    total++;
    if (data[(y * width + x) * 4 + 3] < 24) transparent++;
  };
  for (let x = 0; x < width; x += 2) {
    sample(x, 0);
    if (height > 1) sample(x, height - 1);
  }
  for (let y = 0; y < height; y += 2) {
    sample(0, y);
    if (width > 1) sample(width - 1, y);
  }
  return total ? transparent / total : 0;
}

function dilateMask(mask, width, height, radius) {
  if (!radius) return mask;
  const result = new Uint8Array(mask.length);
  for (let y = 0; y < height; y++) {
    const y0 = Math.max(0, y - radius);
    const y1 = Math.min(height - 1, y + radius);
    for (let x = 0; x < width; x++) {
      if (!mask[y * width + x]) continue;
      const x0 = Math.max(0, x - radius);
      const x1 = Math.min(width - 1, x + radius);
      for (let yy = y0; yy <= y1; yy++) {
        const row = yy * width;
        result.fill(1, row + x0, row + x1 + 1);
      }
    }
  }
  return result;
}

function labelComponents(mask, width, height) {
  const labels = new Int32Array(width * height);
  const queue = new Int32Array(width * height);
  let componentCount = 0;
  for (let start = 0; start < mask.length; start++) {
    if (!mask[start] || labels[start]) continue;
    componentCount++;
    let head = 0;
    let tail = 0;
    queue[tail++] = start;
    labels[start] = componentCount;
    while (head < tail) {
      const index = queue[head++];
      const x = index % width;
      const y = (index / width) | 0;
      for (let dy = -1; dy <= 1; dy++) {
        const ny = y + dy;
        if (ny < 0 || ny >= height) continue;
        for (let dx = -1; dx <= 1; dx++) {
          if (!dx && !dy) continue;
          const nx = x + dx;
          if (nx < 0 || nx >= width) continue;
          const neighbor = ny * width + nx;
          if (mask[neighbor] && !labels[neighbor]) {
            labels[neighbor] = componentCount;
            queue[tail++] = neighbor;
          }
        }
      }
    }
  }
  return { labels, componentCount };
}

function makeCandidate(sourceImageData, labels, label, bounds, area, settings, index) {
  const { width: imageWidth, height: imageHeight, data } = sourceImageData;
  const padding = Math.max(0, Math.round(settings.padding || 0));
  const x = Math.max(0, bounds.minX - padding);
  const y = Math.max(0, bounds.minY - padding);
  const right = Math.min(imageWidth - 1, bounds.maxX + padding);
  const bottom = Math.min(imageHeight - 1, bounds.maxY + padding);
  const width = right - x + 1;
  const height = bottom - y + 1;
  const canvas = createCanvas(width, height);
  const ctx = canvas.getContext('2d');
  const output = ctx.createImageData(width, height);
  for (let yy = y; yy <= bottom; yy++) {
    for (let xx = x; xx <= right; xx++) {
      const sourceIndex = yy * imageWidth + xx;
      if (labels[sourceIndex] !== label) continue;
      const sourceOffset = sourceIndex * 4;
      const targetOffset = ((yy - y) * width + (xx - x)) * 4;
      output.data[targetOffset] = data[sourceOffset];
      output.data[targetOffset + 1] = data[sourceOffset + 1];
      output.data[targetOffset + 2] = data[sourceOffset + 2];
      output.data[targetOffset + 3] = data[sourceOffset + 3];
    }
  }
  ctx.putImageData(output, 0, 0);
  return {
    id: uid('candidate'),
    index,
    canvas,
    x,
    y,
    width,
    height,
    area,
    selected: true,
  };
}

export async function segmentImage(sourceCanvas, settings = {}) {
  const options = { ...SEGMENT_DEFAULTS, ...settings };
  const width = sourceCanvas.width;
  const height = sourceCanvas.height;
  if (width * height > 4096 * 4096) throw new Error('图片像素过大，请先缩小到 4096 × 4096 以内。');
  const imageData = imageDataFromCanvas(sourceCanvas);
  const data = imageData.data;
  const transparentRatio = borderTransparentRatio(data, width, height);
  const mode = options.backgroundMode === 'auto'
    ? (transparentRatio > 0.18 ? 'transparent' : 'color')
    : options.backgroundMode;
  const background = mode === 'color' && options.backgroundMode === 'auto'
    ? dominantBorderColor(data, width, height)
    : hexToRgb(options.backgroundColor);
  const tolerance = clamp(Number(options.tolerance) || 0, 0, 255);
  const foreground = new Uint8Array(width * height);
  let foregroundCount = 0;
  for (let pixel = 0; pixel < width * height; pixel++) {
    const offset = pixel * 4;
    const alpha = data[offset + 3];
    let isForeground = alpha > 20;
    if (isForeground && mode === 'color') {
      const distance = colorDistance(data[offset], data[offset + 1], data[offset + 2], background);
      isForeground = distance > tolerance;
    }
    if (isForeground) {
      foreground[pixel] = 1;
      foregroundCount++;
    }
  }
  if (!foregroundCount) {
    return { candidates: [], mode, background, foregroundCount, sourceWidth: width, sourceHeight: height };
  }
  const gap = clamp(Math.round(Number(options.gap) || 0), 0, 4);
  const workMask = dilateMask(foreground, width, height, gap);
  const { labels, componentCount } = labelComponents(workMask, width, height);
  const stats = Array.from({ length: componentCount + 1 }, () => ({
    minX: width, minY: height, maxX: -1, maxY: -1, area: 0,
  }));
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const pixel = y * width + x;
      const label = labels[pixel];
      if (!label || !foreground[pixel]) continue;
      const bounds = stats[label];
      bounds.area++;
      if (x < bounds.minX) bounds.minX = x;
      if (x > bounds.maxX) bounds.maxX = x;
      if (y < bounds.minY) bounds.minY = y;
      if (y > bounds.maxY) bounds.maxY = y;
    }
  }
  const minArea = Math.max(1, Number(options.minArea) || 1);
  const candidates = [];
  for (let label = 1; label <= componentCount; label++) {
    const bounds = stats[label];
    if (!bounds.area || bounds.area < minArea) continue;
    if (bounds.maxX - bounds.minX + 1 >= width && bounds.maxY - bounds.minY + 1 >= height && bounds.area > width * height * 0.94) {
      // 几乎覆盖整图的连通域仍保留，由用户决定是否入库；不静默丢内容。
    }
    candidates.push(makeCandidate(imageData, labels, label, bounds, bounds.area, options, candidates.length + 1));
  }
  candidates.sort((a, b) => a.y - b.y || a.x - b.x);
  candidates.forEach((candidate, index) => { candidate.index = index + 1; });
  return { candidates, mode, background, backgroundHex: rgbToHex(background), foregroundCount, sourceWidth: width, sourceHeight: height };
}

export function suggestBackgroundColor(sourceCanvas) {
  const imageData = imageDataFromCanvas(sourceCanvas);
  const color = dominantBorderColor(imageData.data, sourceCanvas.width, sourceCanvas.height);
  return `#${[color.r, color.g, color.b].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
}

export function extractManualRegions(sourceCanvas, regions, settings = {}) {
  if (!regions?.length) return [];
  const options = { ...SEGMENT_DEFAULTS, ...settings };
  const imageData = imageDataFromCanvas(sourceCanvas);
  const { width: imageWidth, height: imageHeight, data } = imageData;
  const transparentRatio = borderTransparentRatio(data, imageWidth, imageHeight);
  const mode = options.backgroundMode === 'auto'
    ? (transparentRatio > 0.18 ? 'transparent' : 'color')
    : options.backgroundMode;
  const background = mode === 'color' && options.backgroundMode === 'auto'
    ? dominantBorderColor(data, imageWidth, imageHeight)
    : hexToRgb(options.backgroundColor);
  const tolerance = clamp(Number(options.tolerance) || 0, 0, 255);
  const removeBackground = options.manualRemoveBackground !== false;

  return regions.map((region, regionIndex) => {
    const bounds = region.bounds;
    const x0 = clamp(Math.floor(bounds.x), 0, imageWidth - 1);
    const y0 = clamp(Math.floor(bounds.y), 0, imageHeight - 1);
    const x1 = clamp(Math.ceil(bounds.x + bounds.width), 0, imageWidth);
    const y1 = clamp(Math.ceil(bounds.y + bounds.height), 0, imageHeight);
    const width = Math.max(1, x1 - x0);
    const height = Math.max(1, y1 - y0);
    const canvas = createCanvas(width, height);
    const ctx = canvas.getContext('2d');
    const output = ctx.createImageData(width, height);
    let visiblePixels = 0;
    let minX = width;
    let minY = height;
    let maxX = -1;
    let maxY = -1;
    for (let y = y0; y < y1; y++) {
      for (let x = x0; x < x1; x++) {
        const inside = region.tool === 'rect'
          ? x >= bounds.x && x <= bounds.x + bounds.width && y >= bounds.y && y <= bounds.y + bounds.height
          : pointInRegion(x + 0.5, y + 0.5, region.points);
        if (!inside) continue;
        const sourceIndex = y * imageWidth + x;
        const offset = sourceIndex * 4;
        const alpha = data[offset + 3];
        let visible = alpha > 20;
        if (visible && removeBackground && mode === 'color') {
          visible = colorDistance(data[offset], data[offset + 1], data[offset + 2], background) > tolerance;
        }
        if (!visible) continue;
        const targetOffset = ((y - y0) * width + (x - x0)) * 4;
        output.data[targetOffset] = data[offset];
        output.data[targetOffset + 1] = data[offset + 1];
        output.data[targetOffset + 2] = data[offset + 2];
        output.data[targetOffset + 3] = alpha;
        visiblePixels++;
        const lx = x - x0;
        const ly = y - y0;
        minX = Math.min(minX, lx);
        minY = Math.min(minY, ly);
        maxX = Math.max(maxX, lx);
        maxY = Math.max(maxY, ly);
      }
    }
    if (!visiblePixels) return null;
    ctx.putImageData(output, 0, 0);
    let cropped = canvas;
    let cropX = 0;
    let cropY = 0;
    if (minX > 0 || minY > 0 || maxX < width - 1 || maxY < height - 1) {
      const padding = Math.max(0, Math.round(options.padding || 0));
      cropX = Math.max(0, minX - padding);
      cropY = Math.max(0, minY - padding);
      const cr = Math.min(width - 1, maxX + padding);
      const cb = Math.min(height - 1, maxY + padding);
      cropped = createCanvas(cr - cropX + 1, cb - cropY + 1);
      cropped.getContext('2d').drawImage(canvas, cropX, cropY, cropped.width, cropped.height, 0, 0, cropped.width, cropped.height);
    }
    return {
      id: uid('candidate'),
      index: regionIndex + 1,
      canvas: cropped,
      x: x0 + cropX,
      y: y0 + cropY,
      width: cropped.width,
      height: cropped.height,
      area: visiblePixels,
      selected: true,
      manual: true,
    };
  }).filter(Boolean);
}

function pointInRegion(x, y, points) {
  if (!points?.length) return false;
  let inside = false;
  for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
    const xi = points[i].x;
    const yi = points[i].y;
    const xj = points[j].x;
    const yj = points[j].y;
    const intersect = ((yi > y) !== (yj > y)) &&
      (x < ((xj - xi) * (y - yi)) / ((yj - yi) || Number.EPSILON) + xi);
    if (intersect) inside = !inside;
  }
  return inside;
}
