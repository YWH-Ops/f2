const DB_NAME = "stardust-world-map-studio";
const DB_VERSION = 1;
const ASSET_STORE = "assets";
const PROJECT_KEY = "stardust.world-map-studio.project.v1";

let dbPromise = null;
let memoryFallback = false;
const memoryAssets = new Map();

function openDb() {
  if (dbPromise) return dbPromise;
  dbPromise = new Promise((resolve, reject) => {
    if (!globalThis.indexedDB) {
      memoryFallback = true;
      resolve(null);
      return;
    }
    const request = indexedDB.open(DB_NAME, DB_VERSION);
    request.onupgradeneeded = () => {
      const db = request.result;
      if (!db.objectStoreNames.contains(ASSET_STORE)) db.createObjectStore(ASSET_STORE, { keyPath: "id" });
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => {
      memoryFallback = true;
      resolve(null);
    };
  });
  return dbPromise;
}

function txDone(tx) {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(tx.error || new Error("IndexedDB transaction aborted"));
  });
}

export async function getAllAssets() {
  const db = await openDb();
  if (!db) return [...memoryAssets.values()];
  return new Promise((resolve, reject) => {
    const tx = db.transaction(ASSET_STORE, "readonly");
    const request = tx.objectStore(ASSET_STORE).getAll();
    request.onsuccess = () => resolve(request.result || []);
    request.onerror = () => reject(request.error);
  });
}

export async function putAsset(asset) {
  const db = await openDb();
  if (!db) {
    memoryAssets.set(asset.id, asset);
    return;
  }
  const tx = db.transaction(ASSET_STORE, "readwrite");
  tx.objectStore(ASSET_STORE).put(asset);
  await txDone(tx);
}

export async function deleteAsset(id) {
  const db = await openDb();
  if (!db) {
    memoryAssets.delete(id);
    return;
  }
  const tx = db.transaction(ASSET_STORE, "readwrite");
  tx.objectStore(ASSET_STORE).delete(id);
  await txDone(tx);
}

export function loadProject() {
  try {
    const raw = localStorage.getItem(PROJECT_KEY);
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

export function saveProject(project) {
  try {
    localStorage.setItem(PROJECT_KEY, JSON.stringify(project));
    return true;
  } catch {
    return false;
  }
}

export function storageIsMemory() {
  return memoryFallback;
}

export function readFileAsDataUrl(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = () => reject(reader.error || new Error(`读取 ${file.name} 失败`));
    reader.readAsDataURL(file);
  });
}

export function loadImage(src) {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error("图片解码失败"));
    image.src = src;
  });
}
