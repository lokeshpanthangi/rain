// The water in the home page hero, drawn with Three.js.
//
// A grid of ink dots lies on a plane seen low and in perspective. Each drop
// is a damped ring wave, worked out in the vertex shader from a buffer of
// drops (x, z, start time, strength). The recursive part: a drop schedules
// smaller drops where its ring will be, and each of those schedules smaller
// ones again. Your own clicks and taps start a level higher than the
// ambient rain, so they make the biggest, deepest echoes.
//
// It only runs on the home page, after the page has painted, when WebGL 2
// works and the visitor hasn't asked to save data. It renders only while
// the hero is on screen and the tab is visible. With reduced motion it draws
// one still frame. Without it, the SVG ripples in the HTML stay in place.
// See docs/DESIGN.md, "The water".

const THREE_URL = "/static/vendor/three-0.187.0/three.module.js";

const INK = "#161814"; // --c-ink; the design has no blue, violet or purple
const MAX_DROPS = 96;
const SPEED = 1.5; // how fast a ring spreads, world units per second
const LIFETIME = 5.5; // seconds a drop keeps moving the water
const AMBIENT_EVERY = 1.15; // seconds between ambient drops, on average
const PLANE = { xMin: -11, xMax: 11, zMin: -18, zMax: 3 };
const GRID_FULL = { cols: 210, rows: 150 };
const GRID_LIGHT = { cols: 128, rows: 96 };

const host = document.querySelector("[data-water]");
const hint = document.querySelector("[data-water-hint]");

if (host && canRun()) {
  const begin = () => start().catch((error) => console.warn("rAIn water could not start", error));
  if (document.readyState === "complete") idle(begin);
  else window.addEventListener("load", () => idle(begin), { once: true });
}

function idle(fn) {
  if ("requestIdleCallback" in window) window.requestIdleCallback(fn, { timeout: 1200 });
  else window.setTimeout(fn, 200);
}

function canRun() {
  if (navigator.connection && navigator.connection.saveData) return false;
  try {
    const probe = document.createElement("canvas");
    return Boolean(probe.getContext("webgl2"));
  } catch {
    return false;
  }
}

function inkRgb() {
  const n = parseInt(INK.slice(1), 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

const VERTEX = /* glsl */ `
  uniform float uTime;
  uniform float uPointScale;
  uniform vec4 uDrops[${MAX_DROPS}];
  varying float vAlpha;

  void main() {
    vec3 p = position;
    float h = 0.0;
    for (int i = 0; i < ${MAX_DROPS}; i++) {
      vec4 d = uDrops[i];
      float age = uTime - d.z;
      if (d.w <= 0.0 || age < 0.0 || age > ${LIFETIME.toFixed(1)}) continue;
      float r = distance(p.xz, d.xy);
      float x = r - age * ${SPEED.toFixed(2)};
      float w = 0.22 + age * 0.12;
      float ring = exp(-x * x / (w * w)) * cos(x * 9.0);
      h += d.w * ring * exp(-age * 0.85) / sqrt(1.0 + r * 1.4);
      h += d.w * 1.4 * exp(-age * 7.0) * exp(-r * r * 16.0);
    }
    h += 0.022 * sin(p.x * 0.7 + uTime * 0.55) * sin(p.z * 0.9 - uTime * 0.4);
    p.y = h;

    vec4 mv = modelViewMatrix * vec4(p, 1.0);
    float dist = -mv.z;
    float lift = clamp(h * 5.0, -0.4, 1.4);
    gl_PointSize = clamp(uPointScale * (1.0 + lift) / dist, 1.0, 7.0);
    float fade = smoothstep(21.0, 7.0, dist);
    vAlpha = clamp(0.34 + h * 3.2, 0.08, 0.95) * fade;
    gl_Position = projectionMatrix * mv;
  }
`;

const FRAGMENT = /* glsl */ `
  uniform vec3 uInk;
  varying float vAlpha;

  void main() {
    vec2 c = gl_PointCoord - 0.5;
    float d = dot(c, c);
    if (d > 0.25) discard;
    gl_FragColor = vec4(uInk, vAlpha * smoothstep(0.25, 0.12, d));
  }
`;

async function start() {
  const THREE = await import(THREE_URL);
  const reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
  const finePointer = window.matchMedia("(hover: hover) and (pointer: fine)").matches;

  const renderer = new THREE.WebGLRenderer({
    antialias: false,
    alpha: true,
    powerPreference: "low-power",
  });
  renderer.setClearColor(0x000000, 0);
  let pixelRatio = Math.min(window.devicePixelRatio || 1, 1.75);
  renderer.setPixelRatio(pixelRatio);
  const canvas = renderer.domElement;
  canvas.setAttribute("aria-hidden", "true");
  host.appendChild(canvas);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(38, 1, 0.1, 60);

  const drops = Array.from({ length: MAX_DROPS }, () => new THREE.Vector4(0, 0, -100, 0));
  let nextSlot = 0;
  const material = new THREE.ShaderMaterial({
    vertexShader: VERTEX,
    fragmentShader: FRAGMENT,
    uniforms: {
      uTime: { value: 0 },
      uPointScale: { value: 14 },
      uDrops: { value: drops },
      uInk: { value: new THREE.Vector3(...inkRgb()) },
    },
    transparent: true,
    depthWrite: false,
  });

  const smallScreen = Math.min(window.innerWidth, window.innerHeight) < 600;
  let grid = smallScreen ? GRID_LIGHT : GRID_FULL;
  let points = new THREE.Points(makeGrid(THREE, grid), material);
  scene.add(points);

  // ---- drops ----
  const clockStart = performance.now();
  const now = () => (performance.now() - clockStart) / 1000;

  function put(x, z, t0, strength) {
    drops[nextSlot].set(x, z, t0, strength);
    nextSlot = (nextSlot + 1) % MAX_DROPS;
  }

  // A drop, and the smaller drops its ring sets off, down to `depth` levels.
  function drop(x, z, strength, depth, t0 = now()) {
    put(x, z, t0, strength);
    if (depth <= 0) return;
    const children = depth >= 2 ? 3 : 2;
    const delay = 0.5 + Math.random() * 0.25;
    const reach = SPEED * delay;
    const turn = Math.random() * Math.PI * 2;
    for (let k = 0; k < children; k++) {
      const a = turn + (k * Math.PI * 2) / children + (Math.random() - 0.5) * 0.7;
      drop(x + Math.cos(a) * reach, z + Math.sin(a) * reach, strength * 0.5, depth - 1, t0 + delay);
    }
  }

  function ambient() {
    const x = (Math.random() - 0.5) * 12;
    const z = -1 - Math.random() * 9;
    drop(x, z, 0.12 + Math.random() * 0.06, 1);
  }

  // ---- size and camera ----
  function resize() {
    const w = host.clientWidth;
    const h = host.clientHeight;
    if (!w || !h) return;
    renderer.setSize(w, h, false);
    const aspect = w / h;
    camera.aspect = aspect;
    // Low and nearly level. On wide screens the canvas covers the whole hero
    // and the horizon sits below the headline; on phones the canvas is its
    // own block under the text, so the camera looks further down.
    const wide = host.offsetTop === 0;
    camera.fov = aspect < 0.8 ? 50 : 38;
    camera.position.set(0, 2.1, 6.5);
    camera.lookAt(0, wide ? 1.3 : 0.2, -2);
    camera.updateProjectionMatrix();
    material.uniforms.uPointScale.value = 13 * pixelRatio * (h / 800);
  }

  // ---- pointer: light rain as you move, a full drop when you press ----
  const raycaster = new THREE.Raycaster();
  const surface = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
  const hit = new THREE.Vector3();
  const ndc = new THREE.Vector2();

  function toWater(event) {
    const rect = host.getBoundingClientRect();
    ndc.set(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1);
    raycaster.setFromCamera(ndc, camera);
    if (!raycaster.ray.intersectPlane(surface, hit)) return null;
    if (hit.x < PLANE.xMin || hit.x > PLANE.xMax || hit.z < PLANE.zMin || hit.z > PLANE.zMax) return null;
    return hit;
  }

  let lastMove = 0;
  let downAt = null;

  function onMove(event) {
    if (event.pointerType !== "mouse" || reduce.matches) return;
    const t = performance.now();
    if (t - lastMove < 170) return;
    lastMove = t;
    const p = toWater(event);
    if (p) drop(p.x, p.z, 0.05, 0);
  }

  function onDown(event) {
    if (reduce.matches) return;
    if (event.pointerType === "mouse") {
      const p = toWater(event);
      if (p) drop(p.x, p.z, 0.32, 2);
    } else {
      downAt = { x: event.clientX, y: event.clientY };
    }
  }

  function onUp(event) {
    if (!downAt || reduce.matches) return;
    const moved = Math.hypot(event.clientX - downAt.x, event.clientY - downAt.y);
    downAt = null;
    if (moved > 10) return; // that was a scroll, not a tap
    const p = toWater(event);
    if (p) drop(p.x, p.z, 0.32, 2);
  }

  host.addEventListener("pointermove", onMove, { passive: true });
  host.addEventListener("pointerdown", onDown, { passive: true });
  host.addEventListener("pointerup", onUp, { passive: true });
  host.addEventListener("pointercancel", () => (downAt = null), { passive: true });

  // ---- loop ----
  let running = false;
  let onScreen = true;
  let frame = 0;
  let nextAmbient = 0;
  let slowFrames = 0;
  let lastFrame = 0;
  let frames = 0;

  function render() {
    material.uniforms.uTime.value = now();
    renderer.render(scene, camera);
  }

  function tick(t) {
    if (!running) return;
    frame = window.requestAnimationFrame(tick);
    const time = now();
    if (time >= nextAmbient) {
      ambient();
      nextAmbient = time + AMBIENT_EVERY * (0.6 + Math.random() * 0.8);
    }
    render();

    // If frames run slow early on, fall back to a coarser grid and 1x pixels.
    if (lastFrame) {
      frames++;
      if (t - lastFrame > 28) slowFrames++;
      if (frames === 90 && slowFrames > 30 && grid !== GRID_LIGHT) {
        grid = GRID_LIGHT;
        points.geometry.dispose();
        scene.remove(points);
        points = new THREE.Points(makeGrid(THREE, grid), material);
        scene.add(points);
        pixelRatio = 1;
        renderer.setPixelRatio(pixelRatio);
        resize();
      }
    }
    lastFrame = t;
  }

  function play() {
    if (running || reduce.matches) return;
    running = true;
    lastFrame = 0;
    frame = window.requestAnimationFrame(tick);
  }

  function pause() {
    running = false;
    window.cancelAnimationFrame(frame);
  }

  function update() {
    if (reduce.matches) {
      pause();
      stillFrame();
    } else if (onScreen && !document.hidden) {
      play();
    } else {
      pause();
    }
  }

  // Reduced motion: one still frame with a few rings frozen mid-spread.
  function stillFrame() {
    const t = now();
    drops.forEach((d) => d.set(0, 0, -100, 0));
    nextSlot = 0;
    drop(1.6, -3.5, 0.32, 2, t - 1.35);
    drop(-3.4, -1.2, 0.18, 1, t - 0.9);
    drop(4.2, -7, 0.14, 1, t - 2.1);
    render();
  }

  new ResizeObserver(() => {
    resize();
    if (!running) render();
  }).observe(host);
  resize();

  new IntersectionObserver((entries) => {
    onScreen = entries.some((e) => e.isIntersecting);
    update();
  }).observe(host);
  document.addEventListener("visibilitychange", update);
  reduce.addEventListener("change", update);

  // A first drop so the water is moving when it fades in.
  if (!reduce.matches) drop(1.6, -3.5, 0.3, 2);
  render();
  host.classList.add("is-live");
  if (hint && !reduce.matches) {
    hint.textContent = finePointer ? "Click the water to make it rain." : "Tap the water to make it rain.";
    hint.hidden = false;
  }
  update();
}

function makeGrid(THREE, { cols, rows }) {
  const positions = new Float32Array(cols * rows * 3);
  let i = 0;
  for (let r = 0; r < rows; r++) {
    // Rows bunch up toward the viewer, so far rows don't crowd on screen.
    const f = r / (rows - 1);
    const z = PLANE.zMin + (PLANE.zMax - PLANE.zMin) * Math.pow(f, 0.8);
    for (let c = 0; c < cols; c++) {
      const x = PLANE.xMin + ((PLANE.xMax - PLANE.xMin) * c) / (cols - 1);
      // A little jitter breaks up moiré lines without looking random.
      positions[i++] = x + (((c * 7919 + r * 104729) % 97) / 97 - 0.5) * 0.04;
      positions[i++] = 0;
      positions[i++] = z;
    }
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  return geometry;
}
