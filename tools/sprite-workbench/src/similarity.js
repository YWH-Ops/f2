const GRID = 16;
const HUE_BINS = 12;

export function extractFeatures(imageData) {
  const { width, height, data } = imageData;
  const silhouette = new Float32Array(GRID * GRID);
  const coverage = new Float32Array(GRID * GRID);
  const hues = new Float32Array(HUE_BINS);
  let visible = 0;
  let red = 0;
  let green = 0;
  let blue = 0;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const offset = (y * width + x) * 4;
      const alpha = data[offset + 3];
      if (alpha <= 20) continue;
      const gx = Math.min(GRID - 1, Math.floor((x / width) * GRID));
      const gy = Math.min(GRID - 1, Math.floor((y / height) * GRID));
      coverage[gy * GRID + gx] += alpha / 255;
      visible++;
      red += data[offset] * alpha / 255;
      green += data[offset + 1] * alpha / 255;
      blue += data[offset + 2] * alpha / 255;
      const max = Math.max(data[offset], data[offset + 1], data[offset + 2]);
      const min = Math.min(data[offset], data[offset + 1], data[offset + 2]);
      const saturation = max === 0 ? 0 : (max - min) / max;
      if (saturation > 0.12 && max > 24) {
        let hue;
        const delta = max - min;
        if (max === data[offset]) hue = ((data[offset + 1] - data[offset + 2]) / delta) % 6;
        else if (max === data[offset + 1]) hue = (data[offset + 2] - data[offset]) / delta + 2;
        else hue = (data[offset] - data[offset + 1]) / delta + 4;
        hue = (hue * 60 + 360) % 360;
        hues[Math.min(HUE_BINS - 1, Math.floor(hue / (360 / HUE_BINS)))] += alpha / 255 * saturation;
      }
    }
  }
  for (let i = 0; i < silhouette.length; i++) {
    silhouette[i] = coverage[i] > 0.08 ? Math.min(1, coverage[i] / 2) : 0;
  }
  let hueTotal = hues.reduce((sum, value) => sum + value, 0);
  if (!hueTotal) hues.fill(0);
  else for (let i = 0; i < hues.length; i++) hues[i] /= hueTotal;
  const totalColor = red + green + blue || 1;
  return {
    silhouette,
    hues,
    aspect: width / height,
    fill: visible / Math.max(1, width * height),
    color: [red / totalColor, green / totalColor, blue / totalColor],
    pixels: visible,
  };
}

export function normalizeStoredFeatures(features) {
  if (!features || typeof features !== 'object') return null;
  if (!Number.isFinite(Number(features.aspect)) || !Number.isFinite(Number(features.fill))) return null;
  if (!features.silhouette || !features.hues || !features.color) return null;
  const silhouette = Float32Array.from({ length: GRID * GRID }, (_, i) => Number(features.silhouette[i]) || 0);
  const hues = Float32Array.from({ length: HUE_BINS }, (_, i) => Number(features.hues[i]) || 0);
  const color = [0, 1, 2].map((i) => Number(features.color[i]) || 0);
  return {
    silhouette,
    hues,
    aspect: Number(features.aspect),
    fill: Number(features.fill),
    color,
    pixels: Number(features.pixels) || 0,
  };
}

export function featureDistance(a, b) {
  if (!a || !b) return 1;
  let intersection = 0;
  let union = 0;
  for (let i = 0; i < a.silhouette.length; i++) {
    const av = a.silhouette[i];
    const bv = b.silhouette[i];
    intersection += Math.min(av, bv);
    union += Math.max(av, bv);
  }
  const silhouetteDistance = union ? 1 - intersection / union : 1;
  let hueIntersection = 0;
  for (let i = 0; i < HUE_BINS; i++) hueIntersection += Math.min(a.hues[i], b.hues[i]);
  const rgbDistance = Math.sqrt(
    (a.color[0] - b.color[0]) ** 2 +
    (a.color[1] - b.color[1]) ** 2 +
    (a.color[2] - b.color[2]) ** 2,
  );
  const colorDistance = (1 - hueIntersection) * 0.72 + Math.min(1, rgbDistance * 1.8) * 0.28;
  const aspectDistance = Math.min(1, Math.abs(Math.log((a.aspect || 1) / (b.aspect || 1))) / Math.log(4));
  const fillDistance = Math.min(1, Math.abs(a.fill - b.fill) * 2.5);
  return silhouetteDistance * 0.46 + colorDistance * 0.28 + aspectDistance * 0.17 + fillDistance * 0.09;
}

export function groupBySimilarity(assets, threshold = 0.29) {
  const groups = [];
  const sorted = [...assets].sort((a, b) => (a.name || '').localeCompare(b.name || '', 'zh-CN'));
  for (const asset of sorted) {
    if (!asset.features) continue;
    let bestGroup = null;
    let bestDistance = Number.POSITIVE_INFINITY;
    for (const group of groups) {
      const distance = featureDistance(asset.features, group.centroid);
      if (distance < bestDistance) {
        bestDistance = distance;
        bestGroup = group;
      }
    }
    if (bestGroup && bestDistance <= threshold) {
      bestGroup.assets.push(asset);
      const count = bestGroup.assets.length;
      for (let i = 0; i < GRID * GRID; i++) {
        bestGroup.centroid.silhouette[i] += (asset.features.silhouette[i] - bestGroup.centroid.silhouette[i]) / count;
      }
      for (let i = 0; i < HUE_BINS; i++) {
        bestGroup.centroid.hues[i] += (asset.features.hues[i] - bestGroup.centroid.hues[i]) / count;
      }
      for (let i = 0; i < bestGroup.centroid.color.length; i++) {
        bestGroup.centroid.color[i] += (asset.features.color[i] - bestGroup.centroid.color[i]) / count;
      }
    } else {
      groups.push({ centroid: structuredClone(asset.features), assets: [asset], distance: bestDistance });
    }
  }
  return groups;
}

export function nearestAssets(asset, candidates, limit = 6) {
  return candidates
    .filter((other) => other.id !== asset.id && other.features && asset.features)
    .map((other) => ({ asset: other, distance: featureDistance(asset.features, other.features) }))
    .sort((a, b) => a.distance - b.distance)
    .slice(0, limit);
}
