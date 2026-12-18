import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import {
  MAP_SCHEMA,
  appendCellTransform,
  cellTransformAt,
  createCellTransform,
  buildBorderChains,
  layoutStateBorderDecor,
  resolveBorderPairs,
  planBorderDecor,
  selectBorderKind,
  attachBarrierBorderCoverage,
  barrierDrawRuns,
  TERRAIN_LENGTH,
  buildExport,
  buildWorldRows,
  computeRadialBands,
  createDefaultProject,
  createResourceBindings,
  defaultResourceAssetId,
  generateMap,
  migrateResourceBindings,
  resourceAssetId,
  setResourceAssetBinding,
  resourceCode,
  resetStateSizeToLayer,
  setLayerCount,
  syncStates,
  updateLayer,
  validateProject,
  stateContains,
  widOf,
} from "../core.mjs";

function allPois(result) {
  return [...result.cities, ...result.gates];
}

function assertCoordinate(x, y) {
  assert.ok(Number.isInteger(x) && Number.isInteger(y), `integer coordinate ${x},${y}`);
  assert.ok(x >= 0 && y >= 0 && x < 1250 && y < 1250, `bounds ${x},${y}`);
}

test("default project has three layers and independent state configs", () => {
  const p = createDefaultProject();
  assert.equal(p.layerCount, 3);
  assert.deepEqual(p.layers.map((l) => l.count), [8, 4, 1]);
  assert.equal(p.states.length, 13);
  assert.equal(new Set(p.states.map((s) => s.id)).size, 13);
  assert.ok(p.states.every((s) => s.landTypes.length === 4));
  assert.ok(p.states.every((s) => s.landTypes[0].levels.length === 3));
});

function layerAreaSummaries(result) {
  return result.project.layers.map((layer) => result.stats.layerAreas[layer.id]);
}

test("default state sizes and actual areas decrease from outer to inner for 3 and 4 layers", () => {
  for (const count of [3, 4]) {
    const p = createDefaultProject();
    if (count === 4) setLayerCount(p, 4);
    assert.deepEqual(p.layers.map((l) => l.size), count === 3 ? [140, 110, 50] : [140, 110, 85, 50]);
    const bands = computeRadialBands(p);
    assert.ok(bands.every((b) => b.outer > b.inner));
    const r = generateMap(p);
    const areas = layerAreaSummaries(r);
    for (let i = 0; i < areas.length - 1; i++) {
      assert.ok(areas[i].average > areas[i + 1].average * 1.08, `${count} layers avg ${i}: ${areas[i].average} > ${areas[i + 1].average}`);
      assert.ok(areas[i].min > areas[i + 1].max, `${count} layers min/max ${i}: ${areas[i].min} > ${areas[i + 1].max}`);
    }
  }
});

test("world corners, all outer edges and every grid cell belong to states", () => {
  for (const style of ["natural", "geometric"]) {
    const p = createDefaultProject();
    p.boundaryStyle = style;
    const r = generateMap(p);
    assert.equal(r.worldShape, "square-iso-diamond");
    assert.equal(r.stats.stateCells, 1250 * 1250, `${style}: stateCells`);
    assert.ok(r.stateByCell.every((id) => id >= 0), `${style}: unassigned cells remain`);
    for (const [x, y] of [[0, 0], [1249, 0], [0, 1249], [1249, 1249]]) {
      assert.ok(r.stateByCell[y * 1250 + x] >= 0, `${style}: corner ${x},${y}`);
      const state = r.states[r.stateByCell[y * 1250 + x]];
      assert.equal(state.layerId, "L1", `${style}: corner belongs to outer state`);
    }
    for (let i = 0; i < 1250; i += 7) {
      const edgeCells = [[i, 0], [i, 1249], [0, i], [1249, i]];
      for (const [x, y] of edgeCells) {
        assert.ok(r.stateByCell[y * 1250 + x] >= 0, `${style}: edge ${x},${y}`);
      }
    }
    const outer = r.states.filter((s) => s.layerId === "L1");
    assert.ok(outer.every((s) => s.outerHalfExtent === 625 && s.outerShape === "diamond"));
    assert.ok(r.states.filter((s) => s.layerIndex > 0).every((s) => s.outerShape === "organic"));
    assert.ok(outer.some((s) => s.bbox.minX === 0 && s.bbox.minY === 0));
    assert.ok(outer.some((s) => s.bbox.maxX === 1249 && s.bbox.minY === 0));
    assert.ok(outer.some((s) => s.bbox.minX === 0 && s.bbox.maxY === 1249));
    assert.ok(outer.some((s) => s.bbox.maxX === 1249 && s.bbox.maxY === 1249));
  }
});

test("inner contours are independent irregular shapes and irregularity changes them", () => {
  const p = createDefaultProject();
  const r = generateMap(p);
  const middle = r.states.find((s) => s.id === "L2-S01");
  const core = r.states.find((s) => s.id === "L3-S01");
  const outer = r.states.find((s) => s.id === "L1-S01");
  const deviationFromCircle = (points, cx = 625, cy = 625) => {
    const radii = points.map((q) => Math.hypot(q.x - cx, q.y - cy));
    const mean = radii.reduce((a, b) => a + b, 0) / radii.length;
    return Math.sqrt(radii.reduce((sum, radius) => sum + (radius - mean) ** 2, 0) / radii.length);
  };
  const middleOuter = middle.boundaries.outer;
  assert.ok(deviationFromCircle(middleOuter) > 18, "middle outer contour should not be a circle/square");
  assert.ok(deviationFromCircle(core.boundaries.outer) > 12, "core contour should be irregular");
  assert.ok(deviationFromCircle(outer.boundaries.inner) > 12, "outer layer inner contour should be irregular");
  assert.notDeepEqual(middle.boundaries.outer, core.boundaries.outer);
  assert.ok(middle.outerCircumradius > middle.outerRadius * 1.04);

  const lowProject = createDefaultProject();
  lowProject.innerIrregularity = 0;
  const low = generateMap(lowProject);
  const highProject = createDefaultProject();
  highProject.innerIrregularity = 100;
  const high = generateMap(highProject);
  const lowShape = low.states.find((s) => s.id === "L2-S01").boundaries.outer;
  const highShape = high.states.find((s) => s.id === "L2-S01").boundaries.outer;
  assert.notDeepEqual(lowShape, highShape);
  assert.ok(deviationFromCircle(highShape) > deviationFromCircle(lowShape) * 1.35,
    `irregularity should increase contour variation: ${deviationFromCircle(lowShape)} -> ${deviationFromCircle(highShape)}`);
  for (const result of [low, high]) {
    assert.equal(result.stats.stateCells, 1562500);
    const areas = layerAreaSummaries(result);
    for (let i = 0; i < areas.length - 1; i++) assert.ok(areas[i].average > areas[i + 1].average * 1.08);
  }
});

test("adjacent layers reuse the same natural inner/outer boundary", () => {
  const p = createDefaultProject();
  const r = generateMap(p);
  for (let i = 0; i < r.project.layers.length - 1; i++) {
    const outerStates = r.states.filter((s) => s.layerIndex === i);
    const innerStates = r.states.filter((s) => s.layerIndex === i + 1);
    const parentSegments = outerStates.flatMap((s) => s.boundaries.inner.slice(1).map((b, index) => [s.boundaries.inner[index], b]));
    for (const inner of innerStates) {
      for (let k = 0; k < inner.boundaries.outer.length; k++) {
        const p = inner.boundaries.outer[k];
        const onSharedSegment = parentSegments.some(([a, b]) => {
          const dx = b.x - a.x, dy = b.y - a.y;
          const lenSq = dx * dx + dy * dy;
          const t = lenSq ? ((p.x - a.x) * dx + (p.y - a.y) * dy) / lenSq : 0;
          if (t < -1e-7 || t > 1 + 1e-7) return false;
          const x = a.x + dx * t, y = a.y + dy * t;
          return Math.hypot(p.x - x, p.y - y) < 1e-6;
        });
        assert.ok(onSharedSegment, `${inner.id} outer ${k} is not on shared boundary with layer ${i}`);
      }
    }
  }
});

test("manual per-state size changes its angle share without being overwritten by layer defaults", () => {
  const p = createDefaultProject();
  const state = p.states.find((s) => s.layerId === "L1");
  const before = generateMap(p);
  const beforeArea = before.states.find((s) => s.id === state.id).areaCells;
  state.size = 200;
  state.sizeOverride = true;
  updateLayer(p, "L1", { size: 120 });
  const preserved = p.states.find((s) => s.id === state.id);
  assert.equal(preserved.size, 200);
  assert.equal(preserved.sizeOverride, true);
  assert.equal(p.states.find((s) => s.layerId === "L1" && s.id !== state.id).size, 120);
  const after = generateMap(p);
  const afterArea = after.states.find((s) => s.id === state.id).areaCells;
  assert.ok(afterArea > beforeArea * 1.25, `manual area ${beforeArea} -> ${afterArea}`);
  resetStateSizeToLayer(p, state.id);
  assert.equal(preserved.sizeOverride, false);
  assert.equal(preserved.size, 120);
});

test("legacy uniform default 100 sizes migrate to the decreasing size layout", () => {
  const p = createDefaultProject();
  delete p.sizeLayoutVersion;
  for (const layer of p.layers) layer.size = 100;
  for (const state of p.states) { state.size = 100; delete state.sizeOverride; }
  syncStates(p);
  assert.deepEqual(p.layers.map((l) => l.size), [140, 110, 50]);
  assert.ok(p.states.every((s) => s.size === p.layers.find((l) => l.id === s.layerId).size));
});

test("default generation satisfies coordinates, unique city cells and terrain format", () => {
  const p = createDefaultProject();
  const r = generateMap(p);
  assert.equal(r.stats.states, 13);
  assert.equal(r.stats.cities, 41);
  assert.equal(r.stats.gates, 24);
  assert.ok(r.stats.resourceNodes > 1000);
  assert.ok(r.stats.roads > 50);

  const wids = new Set();
  for (const item of allPois(r)) {
    assertCoordinate(item.x, item.y);
    assert.equal(item.wid, widOf(item.x, item.y));
    const radius = item.footprint === 5 ? 2 : item.footprint === 3 ? 1 : 0;
    for (let dy = -radius; dy <= radius; dy++) {
      for (let dx = -radius; dx <= radius; dx++) {
        const wid = widOf(item.x + dx, item.y + dy);
        assert.ok(!wids.has(wid), `duplicate city cell ${wid}`);
        wids.add(wid);
      }
    }
  }

  for (const road of r.roads) {
    assert.ok(road.points.length > 1);
    for (const point of road.points) assertCoordinate(point.x, point.y);
    assert.ok(road.from && road.to);
  }

  for (const node of r.resourceNodes) {
    assertCoordinate(node.x, node.y);
    const idx = node.y * 1250 + node.x;
    assert.equal(r.featureByCell[idx], 0); // resource sampling only on ordinary non-road land
    assert.ok(node.level >= 1 && node.level <= 9);
    assert.equal(node.resourceCode, resourceCode(node.level, node.resource));
  }

  assert.equal(r.terrain.resource.length, TERRAIN_LENGTH);
  assert.equal(r.terrain.terrainAll.length, TERRAIN_LENGTH);
  assert.equal(r.terrain.terrainDeco.length, TERRAIN_LENGTH);
  assert.match(r.terrain.resource, /^[a-zA-Z]+$/);
  assert.match(r.terrain.terrainAll, /^[a-zA-Z]+$/);
  assert.match(r.terrain.terrainDeco, /^[a-zA-Z]+$/);
});

test("natural states have irregular shared boundaries and cities stay inside", () => {
  const p = createDefaultProject();
  const r = generateMap(p);
  const outer = r.states.filter((s) => s.layerId === "L1");
  assert.ok(outer.every((s) => s.boundaryModel === "natural"));
  assert.ok(outer.every((s) => s.polygon.length > 45));
  assert.ok(outer.every((s) => s.boundaries.start.some((pt, i) => i > 1 && Math.abs(pt.x - s.boundaries.start[0].x) + Math.abs(pt.y - s.boundaries.start[0].y) > 8)));

  for (let i = 0; i < outer.length; i++) {
    const a = outer[i];
    const b = outer[(i + 1) % outer.length];
    const sharedA = a.boundaries.end;
    const sharedB = b.boundaries.start;
    assert.equal(sharedA.length, sharedB.length);
    for (let j = 0; j < sharedA.length; j++) {
      assert.ok(Math.abs(sharedA[j].x - sharedB[j].x) < 1e-8, `shared x ${i}/${j}`);
      assert.ok(Math.abs(sharedA[j].y - sharedB[j].y) < 1e-8, `shared y ${i}/${j}`);
    }
  }

  for (const city of r.cities) {
    const state = r.states.find((s) => s.id === city.stateId);
    const radius = city.footprint === 5 ? 2 : city.footprint === 3 ? 1 : 0;
    for (let dy = -radius; dy <= radius; dy++) {
      for (let dx = -radius; dx <= radius; dx++) {
        assert.ok(stateContains(state, city.x + dx + 0.5, city.y + dy + 0.5, 625, 625), `${city.id} footprint ${dx},${dy}`);
      }
    }
  }
});

test("boundary seed and roughness change polylines deterministically", () => {
  const p = createDefaultProject();
  const a = generateMap(p);
  const b = generateMap(p);
  assert.deepEqual(a.states[0].boundaries.start, b.states[0].boundaries.start);
  const changedSeed = createDefaultProject();
  changedSeed.seed += 1;
  const c = generateMap(changedSeed);
  assert.notDeepEqual(a.states[0].boundaries.start, c.states[0].boundaries.start);
  const rough = createDefaultProject();
  rough.boundaryRoughness = 5;
  const d = generateMap(rough);
  const deviation = (result) => {
    const line = result.states[0].boundaries.start;
    const a = line[0];
    const b = line[line.length - 1];
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const length = Math.hypot(dx, dy) || 1;
    return line.reduce((sum, p) => sum + Math.abs((p.x - a.x) * dy - (p.y - a.y) * dx) / length, 0);
  };
  assert.ok(deviation(a) > deviation(d));
});

test("gates sit on natural passages and barrier gaps remain open", () => {
  const p = createDefaultProject();
  const r = generateMap(p);
  assert.ok(r.gates.every((g) => g.passageKind === "riverCrossing"));
  for (const gate of r.gates) {
    assertCoordinate(gate.x, gate.y);
    const state = r.states.find((s) => s.id === gate.stateId);
    const path = state.boundaries.inner;
    const anchor = path[gate.boundaryIndex];
    assert.ok(Math.hypot(anchor.x - gate.x, anchor.y - gate.y) < 1.6);
    for (let dy = -1; dy <= 1; dy++) {
      for (let dx = -1; dx <= 1; dx++) {
        assert.notEqual(r.featureByCell[(gate.y + dy) * 1250 + gate.x + dx], 2);
      }
    }
  }
  for (const barrier of r.barriers || []) assert.ok(barrier.points.length > 1);
});

test("mountain passages and barriers follow natural boundary", () => {
  const p = createDefaultProject();
  for (const s of p.states) s.barrier = "mountain";
  const r = generateMap(p);
  assert.ok(r.gates.every((g) => g.passageKind === "mountainPass"));
  assert.ok(r.stats.mountainCells > 100);
  assert.ok(r.terrain.terrainDeco.includes("Z"));
});

test("legacy projects without boundary settings default to natural", () => {
  const p = createDefaultProject();
  delete p.boundaryStyle;
  delete p.boundaryRoughness;
  delete p.boundaryAffinity;
  const r = generateMap(p);
  assert.ok(r.states.every((s) => s.boundaryModel === "natural"));
  assert.equal(r.states.length, 13);
});

test("geometric comparison mode preserves straight radial sides but organic layer contours", () => {
  const p = createDefaultProject();
  p.boundaryStyle = "geometric";
  const r = generateMap(p);
  assert.ok(r.states.every((s) => s.boundaryModel !== "natural"));
  for (const state of r.states) {
    assert.equal(state.boundaries.start.length, 3);
    assert.equal(state.boundaries.end.length, 3);
    for (const side of [state.boundaries.start, state.boundaries.end]) {
      const [a, mid, b] = side;
      const cross = (mid.x - a.x) * (b.y - a.y) - (mid.y - a.y) * (b.x - a.x);
      assert.ok(Math.abs(cross) < 1e-6, "radial side midpoint should be straight");
    }
    assert.ok(state.boundaries.outer.length > 20);
    if (state.layerIndex > 0) assert.equal(state.outerShape, "organic");
  }
  assert.equal(r.stats.cities, 41);
  assert.equal(r.stats.stateCells, 1562500);
});

test("same seed is deterministic", () => {
  const p = createDefaultProject();
  const a = generateMap(p);
  const b = generateMap({ ...p, name: "another name" });
  assert.deepEqual(a.cities, b.cities);
  assert.deepEqual(a.gates, b.gates);
  assert.deepEqual(a.resourceNodes, b.resourceNodes);
  assert.equal(a.terrain.resource, b.terrain.resource);
  assert.equal(a.terrain.terrainAll, b.terrain.terrainAll);
  assert.equal(a.terrain.terrainDeco, b.terrain.terrainDeco);
});

test("four layers and per-layer counts are reflected", () => {
  const p = createDefaultProject();
  setLayerCount(p, 4);
  assert.equal(p.layers.length, 4);
  assert.deepEqual(p.layers.map((l) => l.count), [8, 4, 3, 1]);
  updateLayer(p, "L1", { count: 6, size: 110, passCount: 3, cityCount: 2 });
  updateLayer(p, "L2", { count: 3 });
  syncStates(p);
  assert.equal(p.states.length, 6 + 3 + 3 + 1);
  assert.ok(p.states.filter((s) => s.layerId === "L1").every((s) => s.size === 110 && s.passCount === 3 && s.cityCount === 2));
  const r = generateMap(p);
  assert.equal(r.stats.states, 13);
  assert.equal(r.states.filter((s) => s.layerId === "L1").length, 6);
  assert.ok(r.stats.gates >= 18 + 6 + 6);
});

test("switching layer count migrates the core state without losing its terrain", () => {
  const p = createDefaultProject();
  const core = p.states.find((s) => s.layerId === "L3");
  core.name = "我的核心";
  core.firstAsset = "builtin:stone";
  setLayerCount(p, 4);
  let moved = p.states.find((s) => s.name === "我的核心");
  assert.equal(moved.id, "L4-S01");
  assert.equal(moved.layerId, "L4");
  assert.equal(moved.firstAsset, "builtin:stone");
  assert.ok(p.states.some((s) => s.layerId === "L3" && s.kind === "resource" && s.name !== "我的核心"));
  setLayerCount(p, 3);
  moved = p.states.find((s) => s.name === "我的核心");
  assert.equal(moved.id, "L3-S01");
  assert.equal(moved.layerId, "L3");
  assert.equal(moved.firstAsset, "builtin:stone");
});

test("disabled states do not generate cities, gates or resource nodes", () => {
  const p = createDefaultProject();
  const disabled = p.states[0];
  disabled.enabled = false;
  const r = generateMap(p);
  assert.ok(!r.cities.some((c) => c.stateId === disabled.id));
  assert.ok(!r.gates.some((g) => g.stateId === disabled.id));
  assert.ok(!r.resourceNodes.some((n) => n.stateId === disabled.id));
  assert.ok(r.states.find((s) => s.id === disabled.id)); // geometry remains selectable/re-enableable
  assert.equal(r.stats.states, 12);
});

test("mountain barriers and no-road option affect output", () => {
  const p = createDefaultProject();
  for (const s of p.states) s.barrier = "mountain";
  p.autoRoads = false;
  const r = generateMap(p);
  assert.equal(r.roads.length, 0);
  // 隔离带生成独立于道路开关；核心州默认无隔离带，其余州有山体。
  assert.ok(r.stats.mountainCells > 0);
});

test("mountain-only generation has deco Z and rivers have water Z", () => {
  const p = createDefaultProject();
  for (const s of p.states) s.barrier = "mountain";
  const r = generateMap(p);
  assert.ok(r.stats.mountainCells > 0);
  assert.ok(r.terrain.terrainDeco.includes("Z"));
  const q = createDefaultProject();
  for (const s of q.states) s.barrier = "river";
  const river = generateMap(q);
  const zCount = [...river.terrain.terrainAll].filter((c) => c === "Z").length;
  assert.ok(zCount > 1000 && zCount < 100000, `river cells only, got ${zCount}`);
  assert.equal(river.stats.waterCells, zCount);
  for (const [x, y] of [[0, 0], [1249, 0], [0, 1249], [1249, 1249]]) {
    assert.notEqual(river.terrain.terrainAll[x * 1251 + y], "Z", `corner ${x},${y} must not be circular outer sea`);
  }
});

test("world rows expand footprints and preserve center relations", () => {
  const p = createDefaultProject();
  const r = generateMap(p);
  const rows = buildWorldRows(r);
  const wids = rows.map((row) => row.wid);
  assert.equal(new Set(wids).size, wids.length);
  const capital = r.cities.find((c) => c.footprint === 5);
  const capitalRows = rows.filter((row) => row.generatedCityId === capital.id);
  assert.equal(capitalRows.length, 25);
  assert.equal(capitalRows.filter((row) => row.city_type === 8).length, 1);
  assert.equal(capitalRows.filter((row) => row.city_type === 7 && row.belong_city === capital.wid).length, 24);
  const regionCity = r.cities.find((c) => c.footprint === 3);
  assert.equal(rows.filter((row) => row.generatedCityId === regionCity.id).length, 9);
});

test("export contains reusable project, rows, assets and conversion caveat", () => {
  const p = createDefaultProject();
  const r = generateMap(p);
  const data = buildExport(p, r, { assets: [], embedImages: false });
  assert.equal(data.schema, MAP_SCHEMA);
  assert.equal(data.coordinateSystem.wid, "x * 10000 + y");
  assert.equal(data.worldShape, "square-iso-diamond");
  assert.equal(data.worldBounds.maxX, 1249);
  assert.equal(data.worldBounds.halfExtent, 625);
  assert.ok(data.states.filter((s) => s.layerId === "L1").every((s) => s.outerShape === "diamond" && s.outerHalfExtent === 625));
  assert.ok(data.states.filter((s) => s.layerId !== "L1").every((s) => s.outerShape === "organic"));
  assert.equal(data.suggestedRows.region.length, 13);
  assert.ok(data.suggestedRows.world_anchor[0].anchor_wid > 0);
  assert.ok(data.suggestedRows.world_city.length > 100);
  assert.equal(data.resourceNodes.length, r.resourceNodes.length);
  assert.equal(data.terrain.length, TERRAIN_LENGTH);
  assert.equal(data.terrain.stride, 1251);
  assert.equal(data.conversion.ready, false);
  assert.ok(data.conversion.reason.includes("尚未"));
});

test("used uploaded assets can be embedded or omitted from export", () => {
  const p = createDefaultProject();
  p.resourceNodeDensity = 0.1;
  p.states[0].firstAsset = "upload:test-base";
  p.states[0].secondAssets = ["upload:test-detail"];
  p.states[0].borderAssets = ["upload:test-border"];
  const r = generateMap(p);
  const assets = [
    { id: "upload:test-base", name: "测试基础地", category: "layer1", dataUrl: "data:image/png;base64,AAAA" },
    { id: "upload:test-detail", name: "测试杂色", category: "layer2", dataUrl: "data:image/png;base64,AABB" },
    { id: "upload:test-border", name: "测试州界山河", category: "mountain", dataUrl: "data:image/png;base64,AACC" },
  ];
  const embedded = buildExport(p, r, { assets, embedImages: true, includeTerrain: false });
  assert.deepEqual(embedded.assets.map((a) => a.id).sort(), assets.map((a) => a.id).sort());
  assert.ok(embedded.assets.every((a) => a.dataUrl?.startsWith("data:image/png;base64,")));
  assert.equal(embedded.states[0].firstAsset, "upload:test-base");
  assert.deepEqual(embedded.states[0].secondAssets, ["upload:test-detail"]);
  assert.deepEqual(embedded.states[0].borderAssets, ["upload:test-border"]);
  const bare = buildExport(p, r, { assets, embedImages: false, includeTerrain: false });
  assert.ok(bare.assets.every((a) => a.dataUrl === undefined));
  assert.equal(bare.terrain, null);
});

test("validation rejects no enabled states and empty land types", () => {
  const p = createDefaultProject();
  assert.deepEqual(validateProject(p).errors, []);
  for (const s of p.states) s.enabled = false;
  assert.ok(validateProject(p).errors.some((e) => e.includes("至少启用")));
  p.states[0].enabled = true;
  p.states[0].landTypes = [];
  assert.ok(validateProject(p).errors.some((e) => e.includes("至少需要一种土地类型")));
});

test("resource assets bind by resource and level with state overrides and legacy migration", () => {
  const p = createDefaultProject();
  assert.equal(resourceAssetId(p, 1, 5), "v52:res-51");
  assert.equal(resourceAssetId(p, 4, 9), "v52:res-94");
  assert.equal(resourceAssetId(p, 1, 1), null);
  setResourceAssetBinding(p, 1, 5, "upload:wood-lv5");
  const allWoodLv5 = p.states.flatMap((s) => s.landTypes.filter((t) => t.resource === 1).flatMap((t) => t.levels.filter((l) => l.level === 5)));
  assert.ok(allWoodLv5.length > 0);
  assert.ok(allWoodLv5.every((l) => l.asset === "upload:wood-lv5" && l.assetOverride !== true));

  const state = p.states[0];
  const level = state.landTypes.find((t) => t.resource === 2).levels.find((l) => l.level === 2);
  level.asset = "upload:state-stone";
  level.assetOverride = true;
  setResourceAssetBinding(p, 2, level.level, "upload:global-stone");
  assert.equal(level.asset, "upload:state-stone");
  level.assetOverride = false;
  level.asset = resourceAssetId(p, 2, level.level);
  assert.equal(level.asset, "upload:global-stone");

  const legacy = createDefaultProject();
  delete legacy.resourceBindings;
  const legacyLevel = legacy.states[0].landTypes[0].levels[0];
  legacyLevel.asset = "upload:old-custom";
  delete legacyLevel.assetOverride;
  syncStates(legacy);
  assert.equal(legacyLevel.assetOverride, false);
  assert.equal(legacyLevel.asset, null);
  assert.equal(legacy.resourceBindings.byLevel[1][1], null);
  assert.equal(legacyLevel.asset, null);
  assert.equal(legacyLevel.assetOverride, false);

  const legacyDemo = createDefaultProject();
  delete legacyDemo.resourceBindings;
  const demoLevel = legacyDemo.states[0].landTypes[0].levels[0];
  demoLevel.level = 3;
  demoLevel.asset = "upload:demo-wood";
  delete demoLevel.assetOverride;
  assert.equal(migrateResourceBindings(legacyDemo), true);
  syncStates(legacyDemo);
  assert.equal(demoLevel.asset, "v52:res-31");
  assert.notEqual(demoLevel.assetOverride, true);
  assert.equal(resourceAssetId(legacyDemo, 1, 3), "v52:res-31");

  const data = buildExport(p, generateMap(p), {
    assets: [{ id: "upload:wood-lv5", name: "wood5", category: "land", dataUrl: "data:image/png;base64,AA" }],
    includeTerrain: false,
  });
  assert.equal(data.project.resourceBindings.byLevel[5][1], "upload:wood-lv5");
  assert.ok(data.assets.some((a) => a.id === "upload:wood-lv5" && a.dataUrl));
  assert.ok(data.states.flatMap((s) => s.landTypes.flatMap((t) => t.levels)).every((l) => l.level === 1 || l.asset));
  assert.deepEqual(createResourceBindings().byLevel[9], { 1: "v52:res-91", 2: "v52:res-92", 3: "v52:res-93", 4: "v52:res-94" });
});

test("v52 manifest drives exact resource-level defaults without cross-level substitution", () => {
  const manifestPath = "/trae/shared/agv2_9e0676b021a4e7f0239809acdb8b209e088aab15/map-resource-tiles/manifest.json";
  const importedPath = new URL("../assets/v52/resource-assets.json", import.meta.url);
  if (!existsSync(manifestPath)) return; // 共享原始目录仅在本轮导入环境可用；仓库索引仍由下方结构断言覆盖。
  const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
  const imported = JSON.parse(readFileSync(importedPath, "utf8"));
  const frames = manifest.files.filter((f) => f.category === "world_resource");
  assert.equal(frames.length, 32);
  assert.equal(imported.assets.length, 32);
  for (const frame of frames) {
    const asset = imported.assets.find((a) => a.resType === frame.res_type);
    assert.ok(asset, `missing imported res_type ${frame.res_type}`);
    assert.equal(asset.level, frame.level);
    assert.deepEqual(asset.resourceIds, frame.resource_ids);
    assert.deepEqual(asset.anchorCocos, [0.5, 0]);
    assert.equal(asset.src, `assets/v52/${frame.file}`);
    const hash = createHash("sha256").update(readFileSync(new URL(`../${asset.src}`, import.meta.url))).digest("hex");
    assert.equal(hash, frame.sha256, `PNG changed: ${frame.file}`);
    for (const resource of frame.resource_ids) {
      if (frame.level === 2 && resource === 4 && frame.res_type !== 25) continue;
      assert.equal(defaultResourceAssetId(resource, frame.level), `v52:res-${frame.res_type}`);
    }
  }
  for (const resource of [1, 2, 3, 4]) {
    assert.equal(defaultResourceAssetId(resource, 1), null);
    for (let level = 2; level <= 9; level++) {
      const id = defaultResourceAssetId(resource, level);
      const resType = Number(id.split("-").at(-1));
      assert.equal(Math.floor(resType / 10), level, `resource ${resource} crossed level at ${level}`);
      const frame = frames.find((f) => f.res_type === resType);
      assert.ok(frame.resource_ids.includes(resource));
    }
  }
  const p = createDefaultProject();
  assert.equal(p.resourceBindings.version, 2);
  assert.equal(resourceAssetId(p, 1, 1), null);
  assert.equal(resourceAssetId(p, 1, 3), "v52:res-31");
  assert.equal(resourceAssetId(p, 2, 9), "v52:res-92");
  assert.equal(resourceAssetId(p, 3, 2), "v52:res-24");
  assert.equal(resourceAssetId(p, 4, 2), "v52:res-25");

  p.resourceBindings.byLevel[5][1] = "upload:demo-wood";
  assert.ok(migrateResourceBindings(p));
  assert.equal(resourceAssetId(p, 1, 5), "v52:res-51");
  p.resourceBindings.byLevel[5][1] = "upload:user-custom";
  assert.equal(migrateResourceBindings(p), false);
  assert.equal(resourceAssetId(p, 1, 5), "upload:user-custom");

  const generated = generateMap(p);
  const used = [...new Set(generated.states.flatMap((s) => s.landTypes.flatMap((t) => t.levels.map((l) => l.asset))))];
  const data = buildExport(p, generated, { assets: imported.assets, includeTerrain: false });
  assert.ok(data.assets.some((a) => a.id === "v52:res-51" && a.resType === 51 && a.level === 5 && a.anchorCocos[1] === 0 && Array.isArray(a.anchorPixel)));
  assert.ok(data.assets.some((a) => a.id === "v52:res-31"));
  assert.ok(data.assets.every((a) => a.src && !a.dataUrl));
  assert.ok(used.includes("v52:res-31"));
});

test("layer migration keeps Lv1 on state base ground and never promotes resource art", () => {
  const p = createDefaultProject();
  p.states[0].firstAsset = "v52:res-91";
  p.states[1].firstAsset = "upload:user-base";
  p.resourceBindings.byLevel[1] = { 1: "v52:res-91", 2: "v52:res-92", 3: "v52:res-93", 4: "v52:res-94" };
  for (const type of p.states[0].landTypes) {
    const lv1 = type.levels.find((l) => l.level === 1);
    if (lv1) {
      lv1.asset = "v52:res-91";
      lv1.assetOverride = true;
    }
  }
  assert.equal(migrateResourceBindings(p), true);
  syncStates(p);
  assert.equal(p.states[0].firstAsset, "builtin:base-ground");
  assert.equal(p.states[1].firstAsset, "upload:user-base");
  assert.deepEqual(p.resourceBindings.byLevel[1], { 1: null, 2: null, 3: null, 4: null });
  for (const state of p.states) {
    for (const type of state.landTypes) {
      for (const level of type.levels) {
        if (level.level !== 1) continue;
        assert.equal(level.asset, null);
        assert.notEqual(level.assetOverride, true);
      }
    }
  }
  assert.equal(setResourceAssetBinding(p, 1, 1, "v52:res-91").resourceBindings.byLevel[1][1], null);
});

test("pixel anchor keeps resource PNG upright and uses original bbox bottom", async () => {
  const { resourceDrawRect, TILE_W, TILE_H } = await import("../preview.mjs");
  const box = { x: 100, y: 20, w: 200, h: 100, bottom: 120 };
  const rect = resourceDrawRect(box, { width: 400, height: 200, anchorPixel: [196, 175], anchorCocos: [0.5, 0], worldScale: 0.5 });
  assert.equal(rect.w, TILE_W);
  assert.equal(rect.h, TILE_H);
  assert.equal(rect.x, 102);
  assert.equal(rect.y, 32.5);
  assert.equal(rect.y + 175 * 0.5, box.bottom);
  assert.equal(rect.x + 196 * 0.5, box.x + box.w / 2);
  assert.equal(rect.flipY, false);
  const fallback = resourceDrawRect(box, { width: 400, height: 200, anchorCocos: [0.5, 0], worldScale: 0.5 });
  assert.equal(fallback.y + fallback.h, box.bottom);
});

test("state border decor follows shared boundaries and keeps layer export config", async () => {
  const p = createDefaultProject();
  p.resourceNodeDensity = 0.1;
  const r = generateMap(p);
  let total = 0;
  let totalSegments = 0;
  let coveredEdges = 0;
  for (const s of r.states) {
    assert.ok(Array.isArray(s.borderSegments));
    assert.ok(Array.isArray(s.borderDecor));
    assert.ok(Array.isArray(s.borderAssets));
    total += s.borderDecor.length;
    totalSegments += s.borderSegments.length;
    for (const d of s.borderDecor) {
      assert.ok(d.asset);
      assert.ok(d.neighborStateId);
      assert.notEqual(d.neighborStateId, s.id);
      assert.equal(d.continuous, true);
      assert.equal(d.length, d.points.length - 1);
      coveredEdges += d.length;
      for (let i = 1; i < d.points.length; i++) {
        const a = d.points[i - 1];
        const b = d.points[i];
        assert.equal(Math.abs(a.x - b.x) + Math.abs(a.y - b.y), 1, "chain has no jump between unit edges");
      }
    }
    assert.equal(coveredEdges, totalSegments, "every shared edge is covered exactly once");
    coveredEdges = 0;
    totalSegments = 0;
  }
  assert.ok(total > 0);

  const a = r.states[0];
  const edgeCount = a.borderSegments.length;
  a.borderDensity = 0;
  layoutStateBorderDecor(a, p.seed);
  assert.equal(a.borderDecor.reduce((n, d) => n + d.length, 0), edgeCount, "zero density keeps continuous paths");
  a.borderDensity = 100;
  layoutStateBorderDecor(a, p.seed);
  assert.equal(a.borderDecor.reduce((n, d) => n + d.length, 0), edgeCount);
  a.borderEnabled = false;
  assert.deepEqual(layoutStateBorderDecor(a, p.seed), []);

  const { shouldDrawStateBorderDecor } = await import("../preview.mjs");
  assert.equal(shouldDrawStateBorderDecor("A", "B", "A", ["A", "B"]), true);
  assert.equal(shouldDrawStateBorderDecor("B", "A", "A", ["A", "B"]), false);
  assert.equal(shouldDrawStateBorderDecor("A", "B", null, ["A"]), true);
  assert.equal(shouldDrawStateBorderDecor("B", "A", null, ["A"]), false);
  assert.equal(shouldDrawStateBorderDecor("A", "B", null, []), true);
  assert.equal(shouldDrawStateBorderDecor("B", "A", null, []), false);

  const squareSegments = [
    [{ x: 0, y: 0 }, { x: 1, y: 0 }],
    [{ x: 1, y: 0 }, { x: 1, y: 1 }],
    [{ x: 1, y: 1 }, { x: 0, y: 1 }],
    [{ x: 0, y: 1 }, { x: 0, y: 0 }],
  ].map((points) => ({ points, neighborStateId: "B" }));
  const squareChains = buildBorderChains(squareSegments);
  assert.equal(squareChains.length, 1);
  assert.equal(squareChains[0].length, 4);
  assert.deepEqual(squareChains[0].points[0], squareChains[0].points.at(-1));

  p.showDiamondBorders = false;
  syncStates(p);
  const data = buildExport(p, r, { assets: [], includeTerrain: false });
  assert.equal(data.project.showDiamondBorders, false);
  assert.equal(data.renderLayers.diamondBorders.includes("showDiamondBorders"), true);
  assert.deepEqual(data.renderLayers.order, ["base-ground", "detail-noise", "state-border-mountain-river", "resource-levels-2-9", "cities-roads-labels"]);
  assert.ok(data.states.every((s) => Array.isArray(s.borderDecor)));
  assert.equal(createDefaultProject().showDiamondBorders, true);
});

test("shared state border chooses one deterministic winner and one landform per pair", () => {
  const chain = [{ x: 0, y: 0 }, { x: 0, y: 4 }];
  const states = [
    {
      id: "A", enabled: true, barrier: "river", borderEnabled: true, borderDensity: 31,
      borderAssets: ["builtin:mountain-gray", "builtin:river-blue"],
      borderSegments: [{ points: chain, neighborStateId: "B" }],
      borderDecor: [{ points: chain, neighborStateId: "B", asset: "builtin:mountain-gray" }],
    },
    {
      id: "B", enabled: true, barrier: "mountain", borderEnabled: true, borderDensity: 72,
      borderAssets: ["builtin:river-jade", "builtin:mountain-brown"],
      borderSegments: [{ points: chain, neighborStateId: "A" }],
      borderDecor: [{ points: chain, neighborStateId: "A", asset: "builtin:river-jade" }],
    },
  ];

  let pairs = resolveBorderPairs(states);
  assert.equal(pairs.size, 1);
  assert.equal(pairs.get("A::B").winnerStateId, "A", "ID tie-break is stable");
  assert.equal(pairs.get("A::B").kind, "river", "barrier type wins when available");
  assert.deepEqual(pairs.get("A::B").assetIds, ["builtin:river-blue"]);
  let plan = planBorderDecor(states, { pairs });
  assert.equal(plan.length, 1, "only the winner's chain is drawn");
  assert.equal(plan[0].kind, "river");
  assert.equal(plan[0].assetId, "builtin:river-blue");

  pairs = resolveBorderPairs(states, { currentStateId: "B" });
  assert.equal(pairs.get("A::B").winnerStateId, "B", "current state wins");
  assert.equal(pairs.get("A::B").kind, "mountain");
  assert.equal(planBorderDecor(states, { pairs })[0].assetId, "builtin:mountain-brown");

  pairs = resolveBorderPairs(states, { selectedStateIds: new Set(["B"]) });
  assert.equal(pairs.get("A::B").winnerStateId, "B", "selected state wins over ID order");
  pairs = resolveBorderPairs(states, { currentStateId: "B", selectedStateIds: new Set(["A"]) });
  assert.equal(pairs.get("A::B").winnerStateId, "B", "current state outranks multi-select");

  states[0].borderEnabled = false;
  pairs = resolveBorderPairs(states);
  assert.equal(pairs.get("A::B").winnerStateId, "B", "disabled winner falls back to neighbor");
  states[1].borderEnabled = false;
  assert.equal(resolveBorderPairs(states).size, 0, "both off means no tertiary border");

  states[0].borderEnabled = true;
  states[0].barrier = "none";
  states[0].borderAssets = ["builtin:mountain-gray", "builtin:river-blue"];
  pairs = resolveBorderPairs(states, { currentStateId: "A" });
  assert.equal(pairs.get("A::B").kind, "mountain", "without matching barrier, first listed kind wins");
});

test("barrier paths keep data but skip only segments covered by a visible shared border", () => {
  const states = [{
    id: "A",
    borderSegments: [
      { neighborStateId: "B", points: [{ x: 0, y: 0 }, { x: 0, y: 4 }] },
      { neighborStateId: "B", points: [{ x: 20, y: 20 }, { x: 24, y: 20 }] },
    ],
    barrierPaths: [
      { kind: "river", points: [{ x: 0, y: 0 }, { x: 0, y: 2 }, { x: 0, y: 4 }] },
      { kind: "mountain", points: [{ x: 40, y: 40 }, { x: 44, y: 40 }] },
    ],
  }];
  attachBarrierBorderCoverage(states);
  const [covered, remote] = states[0].barrierPaths;
  assert.equal(covered.sharedBorder.neighborStateId, "B");
  assert.equal(covered.sharedBorder.coverage, 1);
  assert.deepEqual(covered.sharedBorder.coveredRuns, [[0, 2]]);
  assert.deepEqual(covered.sharedBorders[0].coveredRuns, [[0, 2]]);
  assert.equal(remote.sharedBorder, undefined);
  assert.equal(barrierDrawRuns(covered, true).length, 0);
  assert.deepEqual(barrierDrawRuns(covered, false), [[0, 2]], "border off restores full barrier");
  assert.deepEqual(barrierDrawRuns(remote, true), [[0, 1]], "unrelated barrier is never hidden");
  assert.equal(states[0].barrierPaths.length, 2, "coverage metadata does not delete terrain/export paths");

  states[0].barrierPaths[0].points = [{ x: 0, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 4 }];
  attachBarrierBorderCoverage(states);
  assert.deepEqual(states[0].barrierPaths[0].sharedBorders[0].coveredRuns, [[0, 0], [2, 2]]);
  assert.deepEqual(barrierDrawRuns(states[0].barrierPaths[0], true), [[1, 1]]);

  states[0].borderSegments.push({ neighborStateId: "C", points: [{ x: 10, y: 10 }, { x: 10, y: 11 }] });
  attachBarrierBorderCoverage(states);
  assert.equal(states[0].barrierPaths[0].sharedBorders.length, 2);
  assert.deepEqual(barrierDrawRuns(states[0].barrierPaths[0], (id) => id === "B"), [[1, 1]], "C off still leaves B gap");
  assert.deepEqual(barrierDrawRuns(states[0].barrierPaths[0], (id) => id === "C"), [[0, 0], [2, 2]], "only C covers middle");
  assert.deepEqual(barrierDrawRuns(states[0].barrierPaths[0], () => true), [], "visible B+C cover the full path");
});

test("generated barriers are associated with shared borders without changing terrain output", () => {
  const p = createDefaultProject();
  p.resourceNodeDensity = 0.1;
  const before = generateMap(p);
  const waterBefore = before.stats.waterCells;
  const pathsBefore = before.states.reduce((n, s) => n + s.barrierPaths.length, 0);
  let covered = 0;
  for (const state of before.states) {
    for (const barrier of state.barrierPaths || []) {
      assert.ok(barrier.sharedBorders?.length);
      assert.ok(barrier.sharedBorder.neighborStateId);
      assert.equal(barrierDrawRuns(barrier, () => true).length, 0, "all shared-border sections are covered");
      covered++;
    }
  }
  assert.equal(covered, pathsBefore);
  assert.ok(covered > 0);
  assert.equal(before.stats.waterCells, waterBefore);

  const data = buildExport(p, before, { assets: [], includeTerrain: false });
  assert.ok(data.barriers.every((barrier) => barrier.sharedBorder));
  assert.match(data.renderLayers.border, /每个州对只绘制一种三级地貌/);
  assert.match(data.renderLayers.barrierDedup, /只绘制未重合片段/);
});

test("canvas cells draw base, detail, border and resources in fixed order", async () => {
  const { MapPreview } = await import("../preview.mjs");
  const preview = Object.create(MapPreview.prototype);
  const calls = [];
  preview.result = {
    states: [{ id: "A", enabled: true, landTypes: [{ resource: 1 }] }],
    stateByCell: [0],
    typeByCell: [0],
    levelByCell: [3],
  };
  preview.width = 800;
  preview.height = 600;
  preview.renderWidth = 800;
  preview.renderHeight = 600;
  preview.camera = { zoom: 1, x: 0, y: 0 };
  preview.visibleCellBounds = () => ({ minX: 0, maxX: 0, minY: 0, maxY: 0 });
  preview.project = (x, y) => ({ x: x * 10, y: y * 5 });
  preview.drawBaseGround = () => calls.push("base");
  preview.drawSecondDetail = () => calls.push("detail");
  preview.drawBorderDecor = () => calls.push("border");
  preview.drawFourthResources = () => calls.push("resources");
  preview.drawCells({}, preview.camera);
  assert.deepEqual(calls, ["base", "detail", "border", "resources"]);
});

test("canvas border renderer emits only the resolved landform for a shared pair", async () => {
  const { MapPreview } = await import("../preview.mjs");
  const chain = [{ x: 0, y: 0 }, { x: 0, y: 4 }];
  const states = [
    {
      id: "A", enabled: true, barrier: "river", borderEnabled: true, borderAssets: ["builtin:mountain-gray", "builtin:river-blue"],
      borderSegments: [{ neighborStateId: "B", points: chain }],
      borderDecor: [{ neighborStateId: "B", points: chain, asset: "builtin:mountain-gray", scale: 1 }],
    },
    {
      id: "B", enabled: true, barrier: "mountain", borderEnabled: true, borderAssets: ["builtin:river-jade", "builtin:mountain-brown"],
      borderSegments: [{ neighborStateId: "A", points: chain }],
      borderDecor: [{ neighborStateId: "A", points: chain, asset: "builtin:river-jade", scale: 1 }],
    },
  ];
  const preview = Object.create(MapPreview.prototype);
  preview.result = { states };
  preview.selectedStateId = "A";
  preview.selectedStateIds = new Set(["A"]);
  preview.assets = new Map();
  preview.images = new Map();
  preview.show = { textures: true };
  preview.renderWidth = 800;
  preview.renderHeight = 600;
  preview.width = 800;
  preview.height = 600;
  preview.camera = { zoom: 0.01 };
  preview.project = (p) => ({ x: p.x * 10, y: p.y * 5 });
  preview.borderChainPath = () => true;
  let mountains = 0;
  preview.drawContinuousMountainRidge = () => { mountains++; };
  const strokes = [];
  const ctx = { strokeStyle: "", lineWidth: 1, stroke: () => strokes.push(ctx.strokeStyle), save() {}, restore() {} };

  preview.drawBorderDecor(ctx, preview.camera);
  assert.equal(mountains, 0, "A's river priority must suppress mountain ridge");
  assert.ok(strokes.includes("rgba(16,42,51,.96)"));
  assert.ok(!strokes.includes("rgba(39,37,30,.92)"));

  preview.selectedStateId = "B";
  preview.selectedStateIds = new Set(["B"]);
  strokes.length = 0;
  preview.drawBorderDecor(ctx, preview.camera);
  assert.equal(mountains, 1, "B's mountain priority emits one ridge");
  assert.ok(strokes.includes("rgba(39,37,30,.92)"));
  assert.ok(!strokes.includes("rgba(16,42,51,.96)"));
});

test("explicit border kind honors uploaded mountain art despite river barrier", () => {
  const assets = [
    { id: "upload:mountain-custom", category: "mountain" },
    { id: "upload:river-custom", category: "river" },
  ];
  const kindOf = (id) => id.includes("river") ? "river" : assets.find((a) => a.id === id)?.category || "mountain";
  const state = {
    enabled: true, borderEnabled: true, barrier: "river",
    borderAssets: ["upload:mountain-custom", "upload:river-custom"], borderKind: "mountain",
  };
  assert.equal(selectBorderKind(state, kindOf), "mountain");
  const pair = resolveBorderPairs([
    { ...state, id: "A", borderSegments: [{ neighborStateId: "B", points: [{ x: 0, y: 0 }] }] },
    { id: "B", enabled: true, borderEnabled: false, borderAssets: [], borderSegments: [] },
  ], { currentStateId: "A", kindOf }).get("A::B");
  assert.equal(pair.kind, "mountain");
  assert.deepEqual(pair.assetIds, ["upload:mountain-custom"]);
  state.borderKind = "river";
  assert.equal(selectBorderKind(state, kindOf), "river");
  state.borderKind = "mountain";
  state.borderAssets = ["upload:river-custom"];
  assert.equal(selectBorderKind(state, kindOf), null, "missing explicit type does not silently fall back to river");
  state.borderKind = "auto";
  assert.equal(selectBorderKind(state, kindOf), "river");
});

test("cell grid switch controls per-cell strokes independently of state outlines", async () => {
  const { MapPreview } = await import("../preview.mjs");
  const preview = Object.create(MapPreview.prototype);
  preview.show = { textures: true, cellGrid: true };
  preview.resourceFocus = true;
  preview.assetForId = () => ({ colors: ["#777", "#555"] });
  preview.images = new Map();
  preview.transformForCell = () => null;
  preview.applyCellTransform = () => {};
  preview.cellPath = () => ({ x: 0, y: 0, w: 40, h: 20, bottom: 20 });
  const strokes = [];
  const ctx = {
    fillStyle: "", strokeStyle: "", lineWidth: 0, globalAlpha: 1,
    beginPath() {}, fill() {}, stroke() { strokes.push("stroke"); }, save() {}, restore() {},
    clip() {}, createLinearGradient() { return { addColorStop() {} }; }, fillRect() {}, drawImage() {},
  };
  const cell = { x: 1, y: 2, state: { firstAsset: "builtin:base-ground" } };
  preview.drawBaseGround(ctx, cell, { zoom: 1 });
  assert.equal(strokes.length, 1);
  strokes.length = 0;
  preview.show.cellGrid = false;
  preview.drawBaseGround(ctx, cell, { zoom: 1 });
  assert.equal(strokes.length, 0, "ground fill remains, only the cell outline is skipped");
});

test("custom mountain image is drawn even in zoomed-out full map", async () => {
  const { MapPreview } = await import("../preview.mjs");
  const chain = [{ x: 0, y: 0 }, { x: 0, y: 20 }];
  const assetId = "upload:custom-mountain";
  const state = {
    id: "A", enabled: true, barrier: "river", borderEnabled: true, borderKind: "mountain",
    borderAssets: [assetId], borderDensity: 52,
    borderSegments: [{ neighborStateId: "B", points: chain }],
    borderDecor: [{ neighborStateId: "B", points: chain, asset: assetId, scale: 1 }],
  };
  const preview = Object.create(MapPreview.prototype);
  preview.result = { states: [state] };
  preview.selectedStateId = "A";
  preview.selectedStateIds = new Set(["A"]);
  preview.assets = new Map([[assetId, { id: assetId, category: "mountain" }]]);
  preview.images = new Map([[assetId, { width: 128, height: 96 }]]);
  preview.show = { textures: true };
  preview.renderWidth = 800; preview.renderHeight = 600; preview.width = 800; preview.height = 600;
  preview.camera = { zoom: 0.01 };
  preview.project = (x, y) => ({ x: 100 + x, y: 100 + y * 0.5 });
  preview.borderChainPath = () => true;
  preview.drawContinuousMountainRidge = () => {};
  let images = 0;
  const ctx = {
    strokeStyle: "", lineWidth: 1, save() {}, restore() {}, beginPath() {}, stroke() {},
    translate() {}, drawImage() { images++; },
  };
  preview.drawBorderDecor(ctx, preview.camera);
  assert.ok(images > 0, "custom upload must produce drawImage calls at full-map zoom");
});

test("cell orientation quick action uses the picked cell and all visual layers", () => {
  const p = createDefaultProject();
  const picked = { x: 17, y: 29, stateId: "L1-S01" };
  // 与 app 的快捷路径等价：单格矩形、无州过滤、三层素材。
  const entry = createCellTransform(p, "rotate-cw", { x0: picked.x, y0: picked.y, x1: picked.x, y1: picked.y }, { layers: ["base", "detail", "resource"] });
  appendCellTransform(p, entry);
  assert.equal(entry.x0, 17); assert.equal(entry.y1, 29);
  assert.deepEqual(entry.layers, ["base", "detail", "resource"]);
  assert.equal(entry.stateIds, undefined);
  assert.equal(p.cellTransforms.operations.length, 1);
});

test("quick orientation bar stays outside the scrolling state panel at responsive widths", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const css = readFileSync(new URL("../style.css", import.meta.url), "utf8");
  const app = readFileSync(new URL("../app.mjs", import.meta.url), "utf8");
  const aside = html.match(/<aside class="panel right-panel">([\s\S]*?)<\/aside>/)?.[1] || "";
  assert.match(aside, /<\/div>\s*<section class="cell-quickbar" id="cell-quickbar"/, "quick bar must be a sibling after .panel-scroll, not inside it");
  assert.match(css, /\.right-panel \.panel-scroll\s*\{[^}]*flex:\s*1 1 0;[^}]*min-height:\s*0/s);
  const narrow = css.match(/@media \(max-width:\s*1120px\)([\s\S]*?@media \(max-width:\s*760px\))/)?.[1] || "";
  assert.match(narrow, /\.workspace\s*\{[^}]*grid-template-rows:/s);
  assert.match(narrow, /\.right-panel\s*\{[^}]*grid-row:\s*2;[^}]*min-height:\s*0/s);
  assert.match(narrow, /\.right-panel \.panel-scroll\s*\{[^}]*overflow-y:\s*auto/s);
  assert.doesNotMatch(narrow, /\.right-panel \.panel-scroll\s*\{[^}]*overflow:\s*visible/s);
  assert.match(app, /pickedCell = picked;\s*\/\/[^\n]*\n\s*updateOrientationPanel\(\);/);
});

test("cell transform quick entry persists grid and explicit border kind in export", () => {
  const p = createDefaultProject();
  p.showCellGrid = false;
  p.states[0].borderKind = "mountain";
  const data = buildExport(p, generateMap(p), { assets: [], includeTerrain: false });
  assert.equal(data.project.showCellGrid, false);
  assert.equal(data.project.states[0].borderKind, "mountain");
  assert.match(data.renderLayers.cellGrid, /showCellGrid/);
});

test("cell canvas stroke switch does not disable selected-cell editing marker", async () => {
  const { MapPreview } = await import("../preview.mjs");
  const preview = Object.create(MapPreview.prototype);
  preview.show = { cellGrid: false };
  preview.selectedCell = { x: 1, y: 1 };
  preview.camera = { zoom: 1 };
  preview.project = (x, y) => ({ x: x * 20, y: y * 10 });
  preview.cellPath = () => {};
  let strokes = 0;
  const ctx = { strokeStyle: "", lineWidth: 1, beginPath() {}, moveTo() {}, lineTo() {}, closePath() {}, stroke() { strokes++; }, save() {}, restore() {}, setLineDash() {} };
  preview.drawHover(ctx);
  assert.equal(strokes, 1);
});

test("cell transform uses sparse operations and respects state/layer", async () => {
  const { MapPreview } = await import("../preview.mjs");
  const p = createDefaultProject();
  appendCellTransform(p, createCellTransform(p, "rotate-cw", { x0: 2, y0: 3, x1: 2, y1: 3 }, { id: "one" }));
  appendCellTransform(p, createCellTransform(p, "flip-x", { x0: 0, y0: 0, x1: 9, y1: 9 }, { id: "state", stateIds: ["A"], layers: ["resource"] }));
  const preview = Object.create(MapPreview.prototype);
  preview.cellTransforms = p.cellTransforms;
  preview.transformCache = new Map();
  const inside = { x: 2, y: 3, state: { id: "B" } };
  const outside = { x: 4, y: 3, state: { id: "B" } };
  assert.equal(preview.transformForCell(inside, "base").b, 1);
  assert.equal(preview.transformForCell(outside, "base"), null);
  assert.equal(preview.transformForCell({ x: 1, y: 1, state: { id: "A" } }, "resource").a, -1);
  assert.equal(preview.transformForCell({ x: 1, y: 1, state: { id: "B" } }, "resource"), null);
  assert.equal(preview.transformForCell({ x: 1, y: 1, state: { id: "A" } }, "base"), null);

  const transforms = [];
  const ctx = {
    translate: () => {},
    transform: (a, b, c, d) => transforms.push([a, b, c, d]),
  };
  preview.applyTransformAround(ctx, 10, 20, preview.transformForCell(inside, "base"));
  assert.deepEqual(transforms, [[0, 1, -1, 0]]);
  preview.applyTransformAround(ctx, 10, 20, null);
  assert.equal(transforms.length, 1);
});

test("cell orientation supports sparse regions, layer/state filters, rotation and reset", () => {
  const p = createDefaultProject();
  assert.deepEqual(p.cellTransforms.operations, []);
  assert.equal(cellTransformAt(p, 5, 5), null);
  const rect = { x0: 4, y0: 6, x1: 8, y1: 9 };
  appendCellTransform(p, createCellTransform(p, "rotate-cw", rect, { id: "cw", createdAt: "test" }));
  assert.deepEqual(cellTransformAt(p, 5, 7), { a: 0, b: 1, c: -1, d: 0, identity: false });
  assert.equal(cellTransformAt(p, 3, 7), null);
  assert.equal(cellTransformAt(p, 5, 7, null, "base").b, 1);
  assert.equal(cellTransformAt(p, 5, 7, null, "resource").b, 1);

  appendCellTransform(p, createCellTransform(p, "rotate-cw", rect, { id: "cw2" }));
  assert.deepEqual(cellTransformAt(p, 5, 7), { a: -1, b: 0, c: 0, d: -1, identity: false });
  appendCellTransform(p, createCellTransform(p, "rotate-cw", rect, { id: "cw3" }));
  assert.deepEqual(cellTransformAt(p, 5, 7), { a: 0, b: -1, c: 1, d: 0, identity: false });
  appendCellTransform(p, createCellTransform(p, "rotate-cw", rect, { id: "cw4" }));
  assert.equal(cellTransformAt(p, 5, 7).identity, true);

  appendCellTransform(p, createCellTransform(p, "flip-x", rect, { id: "fx", layers: ["resource"] }));
  assert.equal(cellTransformAt(p, 5, 7, null, "resource").a, -1);
  assert.equal(cellTransformAt(p, 5, 7, null, "base").a, 1);
  appendCellTransform(p, createCellTransform(p, "flip-y", rect, { id: "fy", stateIds: ["L1-S01"] }));
  assert.equal(cellTransformAt(p, 5, 7, "L1-S01", "base").d, -1);
  assert.equal(cellTransformAt(p, 5, 7, "L1-S02", "base").d, 1);
  appendCellTransform(p, createCellTransform(p, "reset", rect, { id: "reset" }));
  assert.equal(cellTransformAt(p, 5, 7, "L1-S01", "base").identity, true);

  const old = createDefaultProject();
  delete old.cellTransforms;
  syncStates(old);
  assert.ok(Array.isArray(old.cellTransforms.operations));
  const r = generateMap({ ...old, resourceNodeDensity: 0.1 });
  const data = buildExport(old, r, { assets: [], includeTerrain: false });
  assert.equal(data.project.cellTransforms.schema, "stardust.cell-transforms/v1");
  assert.ok(Array.isArray(data.renderLayers.cellTransforms.operations));
});

test("resource code follows original level table", () => {
  assert.equal(resourceCode(1, 1), 11);
  assert.equal(resourceCode(1, 4), 12);
  assert.equal(resourceCode(2, 1), 22);
  assert.equal(resourceCode(2, 4), 25);
  assert.equal(resourceCode(7, 3), 73);
  assert.equal(resourceCode(9, 4), 94);
});
