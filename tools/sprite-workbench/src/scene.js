function drawCheckerboard(ctx, width, height, zoom) {
  const size = 16;
  ctx.save();
  ctx.fillStyle = '#151c18';
  ctx.fillRect(0, 0, width, height);
  const tile = Math.max(4, size);
  const startX = Math.floor(0 / tile);
  const startY = Math.floor(0 / tile);
  for (let y = startY; y < Math.ceil(height / tile); y++) {
    for (let x = startX; x < Math.ceil(width / tile); x++) {
      if ((x + y) % 2) {
        ctx.fillStyle = '#1a221e';
        ctx.fillRect(x * tile, y * tile, tile, tile);
      }
    }
  }
  ctx.restore();
}

function drawGrid(ctx, width, height, zoom) {
  const step = 32;
  ctx.save();
  ctx.beginPath();
  for (let x = step; x < width; x += step) {
    ctx.moveTo(x + .5, 0);
    ctx.lineTo(x + .5, height);
  }
  for (let y = step; y < height; y += step) {
    ctx.moveTo(0, y + .5);
    ctx.lineTo(width, y + .5);
  }
  ctx.strokeStyle = 'rgba(220,235,224,.055)';
  ctx.lineWidth = 1 / Math.max(0.2, zoom);
  ctx.stroke();
  const major = step * 4;
  ctx.beginPath();
  for (let x = major; x < width; x += major) {
    ctx.moveTo(x + .5, 0);
    ctx.lineTo(x + .5, height);
  }
  for (let y = major; y < height; y += major) {
    ctx.moveTo(0, y + .5);
    ctx.lineTo(width, y + .5);
  }
  ctx.strokeStyle = 'rgba(220,235,224,.08)';
  ctx.stroke();
  ctx.restore();
}

function drawSelection(ctx, item, source, zoom) {
  const width = source.width * item.scale;
  const height = source.height * item.scale;
  const inverseZoom = 1 / Math.max(0.05, zoom || 1);
  ctx.save();
  ctx.translate(item.x, item.y);
  ctx.rotate(item.rotation * Math.PI / 180);
  ctx.strokeStyle = '#77d7ba';
  ctx.lineWidth = 1.2 * inverseZoom;
  ctx.setLineDash([5 * inverseZoom, 3 * inverseZoom]);
  ctx.strokeRect(-width / 2, -height / 2, width, height);
  ctx.setLineDash([]);
  const handleOffset = 18 * inverseZoom;
  const handleY = -height / 2 - handleOffset;
  ctx.beginPath();
  ctx.moveTo(0, -height / 2);
  ctx.lineTo(0, handleY);
  ctx.strokeStyle = 'rgba(119,215,186,.8)';
  ctx.lineWidth = 1 * inverseZoom;
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(0, handleY, 4.5 * inverseZoom, 0, Math.PI * 2);
  ctx.fillStyle = '#77d7ba';
  ctx.fill();
  ctx.strokeStyle = '#15251e';
  ctx.lineWidth = 1.5 * inverseZoom;
  ctx.stroke();
  const corner = 3 * inverseZoom;
  for (const x of [-width / 2, width / 2]) {
    for (const y of [-height / 2, height / 2]) {
      ctx.fillStyle = '#d8fff0';
      ctx.fillRect(x - corner, y - corner, corner * 2, corner * 2);
    }
  }
  ctx.restore();
}

export function renderScene(ctx, scene, renderItems, options = {}) {
  const { selectedItemId = null, showSelection = true, zoom = 1, exportMode = false } = options;
  const { width, height } = scene;
  ctx.clearRect(0, 0, width, height);
  if (scene.backgroundMode === 'transparent') {
    if (!exportMode) drawCheckerboard(ctx, width, height, zoom);
  } else {
    ctx.fillStyle = scene.background || '#17211b';
    ctx.fillRect(0, 0, width, height);
  }
  if (scene.grid && !exportMode) drawGrid(ctx, width, height, zoom);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  for (const { item, source } of renderItems) {
    if (!item.visible || !source) continue;
    const drawWidth = source.width * item.scale;
    const drawHeight = source.height * item.scale;
    ctx.save();
    ctx.globalAlpha = item.opacity ?? 1;
    ctx.translate(item.x, item.y);
    ctx.rotate((item.rotation || 0) * Math.PI / 180);
    ctx.drawImage(source, -drawWidth / 2, -drawHeight / 2, drawWidth, drawHeight);
    ctx.restore();
  }
  if (showSelection && selectedItemId && !exportMode) {
    const match = renderItems.find((entry) => entry.item.id === selectedItemId);
    if (match) drawSelection(ctx, match.item, match.source, zoom);
  }
}
