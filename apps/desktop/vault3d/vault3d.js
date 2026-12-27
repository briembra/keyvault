/*! Kluisje 3D home screen, Apache-2.0. Contains three.js, MIT, Copyright 2010-2026 three.js authors. */
// Draws the vault and reports what the user does. It never receives a secret: only names and connections.
import * as THREE from "three";
import { RoundedBoxGeometry } from "three/examples/jsm/geometries/RoundedBoxGeometry.js";

const V3 = THREE.Vector3;
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const lerp = (a, b, t) => a + (b - a) * t;
const damp = (a, b, k, dt) => lerp(a, b, 1 - Math.exp(-k * dt));
const smooth = t => { t = clamp(t, 0, 1); return t * t * (3 - 2 * t); };
const outBack = t => { t = clamp(t, 0, 1); const c = 1.35; return 1 + (c + 1) * Math.pow(t - 1, 3) + c * Math.pow(t - 1, 2); };
const FONT = '"B612","Segoe UI",system-ui,sans-serif';
const MONO = '"B612 Mono",Consolas,monospace';
const DECK_Y = -5.3;
const NET_FLOOR = -2.95;

/* Where things live, in 3D and on the flat map. */
// More than six keys or five websites get a second column next to the first, so nothing hides behind something else.
function slot(kind, i, count, keys = 0) {
  const two = count > (kind === "key" ? 6 : 5), rows = two ? Math.ceil(count / 2) : 5;
  const row = i % rows, col = two ? Math.floor(i / rows) : 0, shift = keys > 6 ? 2.8 : 0;
  switch (kind) {
    case "core": return { a: new V3(0, 0.75, 0), b: new V3(0, 0.8, 0) };
    case "tool": return { a: new V3(-4.75 + (i % 2) * 0.3, count > 2 ? 3.5 - i * (5.5 / (count - 1)) : 2.5 - i * 3.6, i % 2 ? 1.1 : -0.7), b: new V3(-4.9, count > 2 ? 3.6 - i * (5.6 / (count - 1)) : 2.4 - i * 3.2, 0) };
    case "key": {
      const n = two ? Math.max(rows, 5) : clamp(count, 5, 6), r = two ? row : i, u = r / (n - 1) - 0.5, y = 6.48 / (n - 1), half = col ? y / 2 : 0;
      return { a: new V3(3.55 + Math.cos(u * 2.4) * (two ? 0.3 : 0.75) + col * 2.8, 4.3 - r * y - half, two ? -col * 0.3 : Math.sin(u * 5.2) * 1.1), b: new V3(4.4 + col * 2.8, 4.2 - r * y - half, 0) };
    }
    case "site": {
      const n = two ? Math.max(rows, 4) : clamp(count, 4, 5), r = two ? row : i, y = 6.36 / (n - 1), m = (n - 1) / 2, half = col ? y / 2 : 0;
      return { a: new V3(8.35 + shift + col * 1.9 - Math.abs(r - m) * 0.25, 4.25 - r * y - half, two ? -0.3 : (r - m) * -0.5 - 0.3), b: new V3(8.5 + shift + col * 1.9, 4.0 - r * y - half, 0) };
    }
    default: {
      const cols = count > 6 ? Math.ceil(count / 2) : Math.max(count, 1), c = i % cols, second = i >= cols ? 1 : 0, deep = count > 6;
      const x = 1.9 + (c - (cols - 1) / 2) * Math.min(1.9, 10.8 / cols);
      return { a: new V3(x + second * 0.25, DECK_Y + 0.62 + second * 0.5, deep ? 0.9 - second * 1.7 : 0.55), b: new V3(x, DECK_Y - 0.2 + (deep ? 0.72 - second * 1.42 : 0), 0.9) };
    }
  }
}
export const isSealed = k => k === "password" || k === "card" || k === "note";
const NEXT = { tool: "core", core: "key", key: "site" };
export function validPair(a, b) { return NEXT[a] === b || NEXT[b] === a; }

/* ---------- geometry helpers ---------- */
function gear({ outer, inner, teeth = 0, tooth = 0.1, duty = 0.5, depth = 0.2, bevel = 0.02, holes = 0 }) {
  const s = new THREE.Shape();
  if (!teeth) s.absarc(0, 0, outer, 0, Math.PI * 2, false);
  else {
    const st = (Math.PI * 2) / teeth, e = st * 0.06;
    for (let i = 0; i < teeth; i++) {
      const a0 = i * st, a1 = a0 + st * duty, a2 = a0 + st;
      const n = 5;
      for (let j = 0; j <= n; j++) { const a = lerp(a0 + e, a1 - e, j / n); s[i || j ? "lineTo" : "moveTo"](Math.cos(a) * outer, Math.sin(a) * outer); }
      for (let j = 0; j <= n; j++) { const a = lerp(a1 + e, a2 - e, j / n); s.lineTo(Math.cos(a) * (outer - tooth), Math.sin(a) * (outer - tooth)); }
    }
    s.closePath();
  }
  const h = new THREE.Path(); h.absarc(0, 0, inner, 0, Math.PI * 2, true); s.holes.push(h);
  if (holes) for (let i = 0; i < holes; i++) {
    const a = (i / holes) * Math.PI * 2, r = (outer - tooth + inner) / 2, p = new THREE.Path();
    p.absarc(Math.cos(a) * r, Math.sin(a) * r, (outer - tooth - inner) * 0.2, 0, Math.PI * 2, true); s.holes.push(p);
  }
  const g = new THREE.ExtrudeGeometry(s, { depth, bevelEnabled: true, bevelSize: bevel, bevelThickness: bevel, bevelSegments: 2, curveSegments: 72 });
  g.translate(0, 0, -depth / 2);
  return g;
}

function studio(renderer) {
  const s = new THREE.Scene();
  s.add(new THREE.Mesh(new THREE.SphereGeometry(20, 16, 8), new THREE.MeshBasicMaterial({ color: 0x050506, side: THREE.BackSide })));
  const box = (w, h, x, y, z, p) => {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ side: THREE.DoubleSide }));
    m.material.color.setScalar(p); m.position.set(x, y, z); m.lookAt(0, 0, 0); s.add(m);
  };
  box(9, 2.2, 0, 9, 3, 9);
  box(1.0, 9, -9, 2, 4, 7);
  box(0.8, 8, 10, 1, 2, 5);
  box(6, 0.5, 2, -7, 6, 1.6);
  box(3.5, 3.5, 4, 5, 9, 1.8);
  box(10, 0.6, 0, 3, -10, 6);
  const p = new THREE.PMREMGenerator(renderer), t = p.fromScene(s, 0.015).texture;
  p.dispose(); return t;
}

const GLASS_V = `varying vec3 vN; varying vec3 vV; varying vec3 vP;
void main(){ vec4 w = modelMatrix*vec4(position,1.); vP = position; vN = normalize(mat3(modelMatrix)*normal); vV = normalize(cameraPosition-w.xyz); gl_Position = projectionMatrix*viewMatrix*w; }`;
const GLASS_F = `varying vec3 vN; varying vec3 vV; varying vec3 vP; uniform float uGain; uniform float uBase; uniform float uHot; uniform float uGrad;
float strip(vec3 r, vec3 d, float w){ return smoothstep(w, 1., dot(r, normalize(d))); }
void main(){ vec3 n = normalize(vN); if(!gl_FrontFacing) n = -n; vec3 v = normalize(vV);
 float f = pow(1.-clamp(dot(n,v),0.,1.), 3.); vec3 r = reflect(-v, n);
 float s = strip(r, vec3(-.8,.55,.5), .93)*.8 + strip(r, vec3(.9,.2,.5), .96)*.5 + strip(r, vec3(.1,1.,.3), .9)*.55 + smoothstep(.02,.0,abs(r.y-.32))*.25;
 s *= .25+.75*smoothstep(-.1,1.,sin(vP.y*1.7+vP.x*2.3+r.x*5.+r.z*3.)); float a = (uBase + f*.5 + s*.42)*uGain*mix(1.,.16+.84*pow(abs(vP.y)/.75,2.5),uGrad) + uHot*(.05+f*.45);
 gl_FragColor = vec4(vec3(.93,.95,1.)*a, a*.55); }`;
function glass(gain = 1, base = 0.03) {
  return new THREE.ShaderMaterial({
    vertexShader: GLASS_V, fragmentShader: GLASS_F, transparent: true, depthWrite: false, side: THREE.DoubleSide,
    blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneMinusSrcAlphaFactor,
    uniforms: { uGain: { value: gain }, uBase: { value: base }, uHot: { value: 0 }, uGrad: { value: 0 } },
  });
}

/* ---------- filament: a camera-facing ribbon bent on the GPU ---------- */
const SEG = 48;
const RIBBON = (() => {
  const g = new THREE.BufferGeometry(), p = [], idx = [];
  for (let i = 0; i <= SEG; i++) { p.push(i / SEG, -1, 0, i / SEG, 1, 0); if (i < SEG) { const a = i * 2; idx.push(a, a + 1, a + 2, a + 1, a + 3, a + 2); } }
  g.setAttribute("position", new THREE.Float32BufferAttribute(p, 3)); g.setIndex(idx); return g;
})();
const FIL_V = `uniform vec3 p0,p1,p2,p3; uniform float uW,uK; varying float vT; varying float vS;
vec3 bz(float t){ float u=1.-t; return u*u*u*p0+3.*u*u*t*p1+3.*u*t*t*p2+t*t*t*p3; }
void main(){ float t=position.x; vec3 P=bz(t); vec3 T=normalize(bz(min(t+.01,1.))-bz(max(t-.01,0.))+1e-5);
 vec3 V=normalize(cameraPosition-P); vec3 S=normalize(cross(T,V)+1e-5); float d=distance(cameraPosition,P);
 P += S*position.y*uW*mix(1.,d*uK/18.,.55); vT=t; vS=position.y; gl_Position=projectionMatrix*viewMatrix*vec4(P,1.); }`;
const FIL_F = `uniform float uPow,uReveal,uSel,uPulse,uPAmp,uDash,uTime; varying float vT; varying float vS;
void main(){ if(vT>uReveal) discard; float a=abs(vS); float core=smoothstep(.26,.05,a); float sheath=pow(1.-a,3.);
 float strand=.5+.5*sin(vS*9.+vT*70.); float d=vT-uPulse; float pul=exp(-d*d*260.)*uPAmp;
 float tail = uPulse>vT ? exp(-(uPulse-vT)*7.)*uPAmp*.5 : 0.;
 float lit = (.34+uSel*.9)*uPow; float dark=.055;
 float dash = mix(1., step(.5, fract(vT*22.-uTime*1.2)), uDash);
 float I = core*(dark+lit) + sheath*strand*(.03+.13*uPow+.16*uSel*uPow) + (core*2.6+sheath*.9)*(pul+tail);
 float tip = smoothstep(.06,.0,uReveal-vT)*step(uReveal,.995); I += tip*core*2.; I*=dash;
 gl_FragColor=vec4(vec3(I), clamp(core*.55,0.,1.)); }`;
const lens = { value: 1 };
function filamentMaterial() {
  const u = () => ({ value: new V3() }); 
  return new THREE.ShaderMaterial({
    vertexShader: FIL_V, fragmentShader: FIL_F, transparent: true, depthWrite: false, side: THREE.DoubleSide,
    blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneMinusSrcAlphaFactor,
    uniforms: { p0: u(), p1: u(), p2: u(), p3: u(), uW: { value: 0.085 }, uK: lens, uPow: { value: 1 }, uReveal: { value: 1 }, uSel: { value: 0 }, uPulse: { value: -1 }, uPAmp: { value: 0 }, uDash: { value: 0 }, uTime: { value: 0 } },
  });
}
const bez = (p, t, o) => {
  const u = 1 - t, a = u * u * u, b = 3 * u * u * t, c = 3 * u * t * t, d = t * t * t;
  return o.set(a * p[0].x + b * p[1].x + c * p[2].x + d * p[3].x, a * p[0].y + b * p[1].y + c * p[2].y + d * p[3].y, a * p[0].z + b * p[1].z + c * p[2].z + d * p[3].z);
};

/* ---------- post: one small blur chain feeds glow, depth of field and the glass panels ---------- */
const FS_V = `varying vec2 vUv; void main(){ vUv=uv; gl_Position=vec4(position.xy,0.,1.); }`;
const DOWN_F = `varying vec2 vUv; uniform sampler2D t; uniform vec2 px; uniform float uBright;
void main(){ vec4 s=vec4(0.); for(int i=0;i<4;i++) for(int j=0;j<4;j++){ vec3 c=min(texture2D(t,vUv+(vec2(float(i),float(j))-1.5)*px*1.35).rgb,vec3(6.)); float l=max(c.r,max(c.g,c.b)); s+=vec4(c,max(l-1.15,0.)); }
 s/=16.; if(uBright<.5) s.a=texture2D(t,vUv).a; gl_FragColor=s; }`;
const BLUR_F = `varying vec2 vUv; uniform sampler2D t; uniform vec2 px;
void main(){ vec4 s=texture2D(t,vUv)*.1964; s+=(texture2D(t,vUv+px*1.411)+texture2D(t,vUv-px*1.411))*.2969; s+=(texture2D(t,vUv+px*3.294)+texture2D(t,vUv-px*3.294))*.0945; s+=(texture2D(t,vUv+px*5.176)+texture2D(t,vUv-px*5.176))*.0104; gl_FragColor=s; }`;
const COMP_F = `varying vec2 vUv; uniform sampler2D tS,tH,tQ,tD,tM; uniform float uDof,uFocus,uNear,uFar,uExp,uRange,uFlash; uniform vec2 uRes; uniform vec4 uR[6];
float lin(float d){ return uNear*uFar/(uFar-d*(uFar-uNear)); }
float box(vec2 p, vec4 r){ vec2 c=r.xy+r.zw*.5; vec2 q=abs(p-c)-r.zw*.5+14.; return length(max(q,0.))+min(max(q.x,q.y),0.)-14.; }
vec3 aces(vec3 x){ return clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),0.,1.); }
void main(){ vec3 S=texture2D(tS,vUv).rgb; vec4 H=texture2D(tH,vUv); vec4 Q=texture2D(tQ,vUv);
 float z=lin(texture2D(tD,vUv).r); float far=smoothstep(.06,.5,abs(z-uFocus)/uRange);
 float m=clamp(texture2D(tM,vUv).r,0.,1.); float coc=uDof*(.42+.58*far)*(1.-m);
 vec3 c = coc<.5 ? mix(S,H.rgb,coc*2.) : mix(H.rgb,Q.rgb,coc*2.-1.);
 float mx=max(Q.r,max(Q.g,Q.b)); vec3 tint=mx>.0001?Q.rgb/mx:vec3(1.); c+=tint*Q.a*.8; c+=uFlash*vec3(.02);
 vec2 p=vec2(vUv.x,1.-vUv.y)*uRes; 
 for(int i=0;i<6;i++){ if(uR[i].z<1.) continue; float d=box(p,uR[i]); float in_=smoothstep(.7,-.7,d);
  float rim=smoothstep(12.,0.,-d); vec2 n=normalize(p-(uR[i].xy+uR[i].zw*.5)+.001); vec3 g=texture2D(tQ,vUv+vec2(-n.x,n.y)*rim*.03).rgb;
  vec3 pan=g*.34+vec3(.0032)+rim*g*.5; c=mix(c,pan,in_); }
 vec2 q=vUv-.5; c*=1.-dot(q,q)*.45; c=aces(c*uExp);
 c=mix(c*12.92,1.055*pow(c,vec3(1./2.4))-.055,step(.0031308,c));
 float nz=fract(52.9829189*fract(dot(gl_FragCoord.xy,vec2(.06711056,.00583715)))); c+=(nz-.5)/255.; gl_FragColor=vec4(c,1.); }`;

export function create(canvas, opts) {
  const cb = Object.assign({ onSelect() {}, onConnect() {}, onReject() {}, onPhase() {}, onBooted() {}, onMoved() {} }, opts);
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: false, alpha: false, powerPreference: "high-performance", stencil: false });
  renderer.info.autoReset = false; renderer.autoClear = false;
  const scene = new THREE.Scene(); scene.background = new THREE.Color(0);
  const camera = new THREE.PerspectiveCamera(36, 1, 0.5, 200);
  scene.environment = studio(renderer);
  const listeners = [];
  const on = (t, e, f, o) => { t.addEventListener(e, f, o); listeners.push(() => t.removeEventListener(e, f, o)); };

  /* materials */
  const metal = (c, r, m = 1, env = 1) => new THREE.MeshStandardMaterial({ color: c, roughness: r, metalness: m, envMapIntensity: env });
  const M = { graphite: metal(0x33353a, 0.42), dark: metal(0x17181b, 0.5), silver: metal(0xc6c8cc, 0.24), steel: metal(0x7d8086, 0.33) };
  const lamp = () => new THREE.MeshBasicMaterial({ color: 0xffffff });

  const key = new THREE.DirectionalLight(0xffffff, 1.6); key.position.set(-5, 9, 8); scene.add(key);
  const cursorLight = new THREE.PointLight(0xffffff, 26, 14, 1.7); scene.add(cursorLight);
  const coreLight = new THREE.PointLight(0xffffff, 30, 15, 1.6); scene.add(coreLight);

  /* ---------- the room: barely lit vault door far behind ---------- */
  const room = new THREE.Group(); room.position.set(1.5, 0.5, -15); scene.add(room);
  const wallMat = metal(0x1d1e21, 0.4, 1, 0.7);
  const w1 = new THREE.Mesh(gear({ outer: 16, inner: 14.2, teeth: 36, tooth: 0.7, depth: 1.4, bevel: 0.08 }), wallMat);
  const w2 = new THREE.Mesh(gear({ outer: 12.6, inner: 11.7, teeth: 0, depth: 1, bevel: 0.08, holes: 48 }), wallMat); w2.position.z = -1;
  room.add(w1, w2);

  /* ---------- armored layer ---------- */
  const deck = new THREE.Group(); deck.position.set(1.9, DECK_Y, 0); scene.add(deck);
  const deckFx = { flare: 0 };
  let shieldMat, roofRibs;
  {
    const slab = new THREE.Mesh(new RoundedBoxGeometry(12.6, 0.42, 3.7, 3, 0.12), M.dark); slab.position.y = -0.3; deck.add(slab);
    const under = new THREE.Mesh(new RoundedBoxGeometry(11.6, 0.3, 3.0, 2, 0.1), M.graphite); under.position.y = -0.66; deck.add(under);
    const rail = new THREE.Mesh(new RoundedBoxGeometry(12.1, 0.2, 0.22, 2, 0.05), M.steel);
    [-1.62, 1.62].forEach(z => { const r = rail.clone(); r.position.set(0, 0.02, z); deck.add(r); });
    const hood = new THREE.Mesh(new THREE.BoxGeometry(11.8, 1.74, 3.0), glass(0.2, 0.01)); hood.position.y = 0.88; hood.renderOrder = 6; deck.add(hood);
    const posts = new THREE.InstancedMesh(new RoundedBoxGeometry(0.16, 1.9, 0.2, 2, 0.04), M.graphite, 10);
    const bolts = new THREE.InstancedMesh(new THREE.CylinderGeometry(0.07, 0.07, 0.08, 6), M.silver, 28);
    const m = new THREE.Matrix4(); let k = 0;
    for (let i = 0; i < 5; i++) for (const z of [-1.55, 1.55]) posts.setMatrixAt(k++, m.makeTranslation(-5.95 + i * 2.975, 0.86, z));
    k = 0; for (let i = 0; i < 14; i++) for (const z of [-1.76, 1.76]) bolts.setMatrixAt(k++, m.makeTranslation(-5.6 + i * 0.8615, -0.06, z));
    roofRibs = new THREE.Group(); roofRibs.add(posts);
    [-1.55, 1.55].forEach(z => { const r = new THREE.Mesh(new RoundedBoxGeometry(12.3, 0.16, 0.24, 2, 0.05), M.graphite); r.position.set(0, 1.84, z); roofRibs.add(r); });
    const ribs = new THREE.InstancedMesh(new RoundedBoxGeometry(0.22, 0.12, 3.1, 2, 0.05), M.graphite, 9);
    for (let i = 0; i < 9; i++) ribs.setMatrixAt(i, m.makeTranslation(-5.95 + i * 1.4875, 1.84, 0));
    roofRibs.add(ribs); deck.add(bolts, roofRibs);
    shieldMat = new THREE.ShaderMaterial({
      transparent: true, depthWrite: false, side: THREE.DoubleSide, blending: THREE.AdditiveBlending,
      uniforms: { uF: { value: 0 }, uC: { value: new V3() } },
      vertexShader: `varying vec2 vP; varying vec3 vW; void main(){ vP=position.xy; vec4 w=modelMatrix*vec4(position,1.); vW=w.xyz; gl_Position=projectionMatrix*viewMatrix*w; }`,
      fragmentShader: `varying vec2 vP; varying vec3 vW; uniform float uF; uniform vec3 uC;
        void main(){ vec2 g=abs(fract(vP*vec2(1.,1.)*1.6+vec2(vP.y*.8,0.))-.5); float l=smoothstep(.47,.5,max(g.x,g.y)); float d=distance(vW,uC); float h=exp(-d*d*.22);
        float e=smoothstep(.1,0.,min(6.2-abs(vP.x),1.72-abs(vP.y))); gl_FragColor=vec4(vec3(1.),(l*h*1.2+h*.18+e*.8)*uF+e*.035); }`,
    });
    const sh = new THREE.Mesh(new THREE.PlaneGeometry(12.4, 3.44), shieldMat); sh.rotation.x = -Math.PI / 2; sh.position.y = 2.02; sh.renderOrder = 7; deck.add(sh);
  }

  /* ---------- node bodies ---------- */
  const nodes = new Map(), links = new Map();
  const world = new THREE.Group(); scene.add(world);
  const portGeo = new THREE.SphereGeometry(0.075, 14, 10), portRing = new THREE.TorusGeometry(0.14, 0.018, 8, 28);
  const proxyMat = new THREE.MeshBasicMaterial({ visible: false });

  function makePort(parent, x, y, z) {
    const g = new THREE.Group(); g.position.set(x, y, z);
    const dot = new THREE.Mesh(portGeo, lamp()), ring = new THREE.Mesh(portRing, metal(0x8a8d93, 0.3)); g.add(dot, ring); parent.add(g);
    return { g, dot, ring, hot: 0 };
  }
  const aniso = Math.min(8, renderer.capabilities.getMaxAnisotropy());

  function engrave(n) {
    const card = n.kind === "card", W = 1024, H = card ? 640 : isSealed(n.kind) ? 560 : 420;
    const mk = () => { const c = document.createElement("canvas"); c.width = W; c.height = H; return c; };
    const base = mk(), glow = mk(), b = base.getContext("2d"), g = glow.getContext("2d");
    const gr = b.createLinearGradient(0, 0, W, H); gr.addColorStop(0, "#5a5d63"); gr.addColorStop(0.5, "#3c3e43"); gr.addColorStop(1, "#4b4e54");
    b.fillStyle = gr; b.fillRect(0, 0, W, H);
    let sd = 7; const rnd = () => (sd = (sd * 16807) % 2147483647) / 2147483647;
    for (let i = 0; i < 420; i++) { b.fillStyle = `rgba(${rnd() > 0.5 ? "255,255,255" : "0,0,0"},${rnd() * 0.05})`; b.fillRect(0, rnd() * H, W, 1 + rnd() * 1.5); }
    b.strokeStyle = "rgba(0,0,0,.55)"; b.lineWidth = 5; b.strokeRect(34, 34, W - 68, H - 68);
    b.strokeStyle = "rgba(255,255,255,.14)"; b.lineWidth = 2; b.strokeRect(37, 38, W - 68, H - 68);
    g.fillStyle = "#000"; g.fillRect(0, 0, W, H);
    const cut = (txt, x, y, font, size, lum, max) => {
      let s = size; b.font = `700 ${s}px ${font}`;
      while (b.measureText(txt).width > max && s > 30) { s -= 3; b.font = `700 ${s}px ${font}`; }
      g.font = b.font;
      b.fillStyle = "rgba(0,0,0,.85)"; b.fillText(txt, x - 2, y - 4);
      b.fillStyle = "rgba(255,255,255,.3)"; b.fillText(txt, x + 1, y + 3);
      b.fillStyle = "#1c1d20"; b.fillText(txt, x, y); g.fillStyle = `rgb(${lum},${lum},${lum})`; g.fillText(txt, x, y);
    };
    if (card) {
      b.fillStyle = "#a9acb2"; b.beginPath(); b.roundRect(84, 90, 150, 112, 18); b.fill(); b.strokeStyle = "rgba(0,0,0,.5)"; b.lineWidth = 4;
      b.beginPath(); b.moveTo(84, 146); b.lineTo(234, 146); b.moveTo(134, 90); b.lineTo(134, 202); b.moveTo(184, 90); b.lineTo(184, 202); b.stroke();
      cut(n.masked, 84, 480, MONO, 138, 170, W - 168);
    } else if (n.kind === "note") {
      b.fillStyle = "#a9acb2"; [[94, 340], [168, 420], [242, 260]].forEach(([y, w]) => b.fillRect(94, y, w, 26)); cut(n.masked, 84, 450, MONO, 138, 170, W - 168);
    } else if (n.kind === "password") {
      b.strokeStyle = "#a9acb2"; b.lineWidth = 22; b.beginPath(); b.arc(164, 170, 44, Math.PI, 0); b.stroke(); b.fillStyle = "#a9acb2"; b.beginPath(); b.roundRect(94, 176, 140, 110, 16); b.fill();
      cut(n.masked, 84, 450, MONO, 138, 170, W - 168);
    } else {
      cut(n.name, 80, 204, FONT, 124, 215, W - 160); cut(n.masked, 80, 336, MONO, 84, 165, W - 160);
    }
    const tex = c => { const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = aniso; return t; };
    return [tex(base), tex(glow)];
  }

  function plate(n, w, h, d) {
    const body = new THREE.Mesh(new RoundedBoxGeometry(w, h, d, 3, 0.045), M.graphite.clone());
    const face = new THREE.Mesh(new THREE.PlaneGeometry(w - 0.07, h - 0.07), new THREE.MeshStandardMaterial({ metalness: 0.75, roughness: 0.42, emissive: 0xffffff, emissiveIntensity: 0.75, envMapIntensity: 0.8 }));
    face.position.z = d / 2 + 0.003; n.face = face;
    const edge = new THREE.Mesh(new RoundedBoxGeometry(w + 0.05, h + 0.05, d * 0.35, 3, 0.03), lamp()); n.edge = edge;
    n.body.add(body, face, edge);
  }
  const shared = new Map();
  function paint(n, again) {
    if (!n.face) return; const m = n.face.material, own = n.kind === "key"; if (own) { m.map?.dispose(); m.emissiveMap?.dispose(); }
    if (!own && again !== true && shared.has(n.kind)) [m.map, m.emissiveMap] = shared.get(n.kind);
    else { [m.map, m.emissiveMap] = engrave(n); if (!own) shared.set(n.kind, [m.map, m.emissiveMap]); }
    m.needsUpdate = true;
  }

  function buildCore(n) {
    const c = (n.core = { close: 0, vel: 0, spin: 0, light: 1 });
    const R = [
      { g: gear({ outer: 1.98, inner: 1.72, teeth: 12, tooth: 0.07, duty: 0.84, depth: 0.26, bevel: 0.03 }), m: M.steel, tilt: [0.32, -0.42], sp: 0.1, from: 5.5 },
      { g: gear({ outer: 1.6, inner: 1.36, teeth: 0, depth: 0.22, bevel: 0.025, holes: 36 }), m: M.graphite, tilt: [-0.62, 0.5], sp: -0.17, from: -4.5 },
      { g: gear({ outer: 1.3, inner: 1.08, teeth: 12, tooth: 0.07, duty: 0.78, depth: 0.3, bevel: 0.02 }), m: M.silver, tilt: [0.85, 0.35], sp: 0.26, from: 4 },
    ];
    c.rings = R.map(r => {
      const tilt = new THREE.Group(), spin = new THREE.Group(), mesh = new THREE.Mesh(r.g, r.m); spin.add(mesh); tilt.add(spin); n.body.add(tilt);
      return { ...r, tiltG: tilt, spin };
    });
    c.seamMat = new THREE.MeshBasicMaterial({ color: 0xffffff });
    [1.69, 1.33].forEach((r, i) => { const s = new THREE.Mesh(new THREE.TorusGeometry(r, 0.012, 6, 120), c.seamMat); c.rings[i ? 1 : 0].spin.add(s); if (i) s.position.z = 0.15; });
    c.orb = new THREE.Group(); n.body.add(c.orb);
    c.glassMat = glass(0.5, 0.008); const sph = new THREE.Mesh(new THREE.SphereGeometry(0.84, 48, 32), c.glassMat); sph.renderOrder = 4;
    c.inner = new THREE.Mesh(new THREE.IcosahedronGeometry(0.5, 0), glass(0.55, 0.02)); c.inner.renderOrder = 3;
    c.lamp = new THREE.Mesh(new THREE.SphereGeometry(0.2, 24, 16), lamp());
    c.cage = new THREE.Mesh(new THREE.TorusGeometry(0.42, 0.02, 8, 64), M.silver); c.cage2 = c.cage.clone();
    c.orb.add(sph, c.inner, c.lamp, c.cage, c.cage2);
    /* six shutter blades: small lugs when open, a solid door when shut */
    const sh = new THREE.Shape(), a = Math.PI / 6 - 0.012; sh.moveTo(0.02, 0); sh.lineTo(Math.cos(a) * 1.05, Math.sin(a) * 1.05); sh.absarc(0, 0, 1.05, a, -a, true); sh.lineTo(0.02, 0);
    const bg = new THREE.ExtrudeGeometry(sh, { depth: 0.12, bevelEnabled: true, bevelSize: 0.014, bevelThickness: 0.02, bevelSegments: 2, curveSegments: 14 });
    c.blades = [];
    for (const side of [1, -1]) for (let i = 0; i < 6; i++) {
      const h = new THREE.Group(), b = new THREE.Mesh(bg, i % 2 ? M.graphite : M.steel); h.rotation.z = (i / 6) * Math.PI * 2; h.add(b); n.body.add(h); c.blades.push({ b, side });
    }
    n.half = new V3(1.9, 1.9, 0.9); n.ports = { l: makePort(n.root, -2.2, 0, 0), r: makePort(n.root, 2.2, 0, 0) };
  }

  function buildNode(d) {
    const n = { ...d, root: new THREE.Group(), body: new THREE.Group(), pos: new V3(), vel: new V3(), home: [new V3(), new V3()], tilt: new THREE.Vector2(), hov: 0, sel: 0, val: 0, hit: 0, grow: 1, seed: Math.random() * 6 };
    n.root.add(n.body); world.add(n.root);
    if (d.kind === "core") buildCore(n);
    else if (d.kind === "tool") {
      const gm = glass(1, 0.05); gm.uniforms.uGrad.value = 1; n.glass = gm;
      const pr = new THREE.CylinderGeometry(0.72, 0.72, 1.5, 3).toNonIndexed(); pr.computeVertexNormals();
      const p = new THREE.Mesh(pr, gm); p.renderOrder = 3;
      const ed = new THREE.LineSegments(new THREE.EdgesGeometry(pr, 20), new THREE.LineBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.55 })); n.edgeLine = ed;
      const cap = new THREE.CylinderGeometry(0.8, 0.8, 0.09, 3); const c1 = new THREE.Mesh(cap, M.steel), c2 = new THREE.Mesh(cap, M.steel); c1.position.y = 0.82; c2.position.y = -0.82;
      n.wick = new THREE.Mesh(new THREE.CylinderGeometry(0.028, 0.028, 1.2, 8), lamp());
      n.spin = new THREE.Group(); n.spin.add(p, ed, c1, c2, n.wick); n.body.add(n.spin);
      n.half = new V3(0.8, 0.95, 0.7); n.ports = { r: makePort(n.root, 0.92, 0, 0) };
    } else if (d.kind === "key") { plate(n, 2.75, 1.13, 0.13); n.half = new V3(1.38, 0.57, 0.2); n.ports = { l: makePort(n.root, -1.54, 0, 0), r: makePort(n.root, 1.54, 0, 0) }; }
    else if (d.kind === "site") {
      const ring = new THREE.Mesh(gear({ outer: 0.72, inner: 0.62, teeth: 3, tooth: 0.045, duty: 0.8, depth: 0.16, bevel: 0.015 }), M.steel);
      const ring2 = new THREE.Mesh(gear({ outer: 0.61, inner: 0.55, teeth: 0, depth: 0.3, bevel: 0.01 }), M.silver);
      n.portal = new THREE.ShaderMaterial({
        transparent: true, depthWrite: false, side: THREE.DoubleSide, blending: THREE.AdditiveBlending, uniforms: { uT: { value: 0 }, uP: { value: 1 }, uHit: { value: 0 } },
        vertexShader: `varying vec2 vP; void main(){ vP=position.xy/.54; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.); }`,
        fragmentShader: `varying vec2 vP; uniform float uT,uP,uHit; void main(){ float r=length(vP); float q=log(r+.06)*5.; float w=.5+.5*sin((q-uT*.55)*6.2831*.5); w=pow(w,6.);
          float edge=smoothstep(.55,1.,r); float I=(w*.34*(.25+edge)+edge*edge*.75+exp(-r*r*14.)*.5+.02)*uP; float k=1.-uHit; I+=uHit*(exp(-pow((r-k*1.05)*7.,2.))*1.7+exp(-r*r*4.)*.9*uHit); gl_FragColor=vec4(vec3(1.),1.)*I*smoothstep(1.,.96,r); }`,
      });
      const disc = new THREE.Mesh(new THREE.CircleGeometry(0.54, 48), n.portal); disc.renderOrder = 3;
      n.ringG = ring; n.body.add(ring, ring2, disc); n.half = new V3(0.74, 0.74, 0.4); n.ports = { l: makePort(n.root, -0.86, 0, 0) };
    } else {
      const c = d.kind === "card"; plate(n, 1.62, c ? 1.01 : 0.886, c ? 0.05 : 0.16); n.half = new V3(0.82, 0.5, 0.15); n.ports = {};
    }
    n.proxy = new THREE.Mesh(new THREE.BoxGeometry(n.half.x * 2, n.half.y * 2, n.half.z * 2), proxyMat); n.proxy.userData.id = d.id; n.root.add(n.proxy);
    paint(n); return n;
  }
  function removeNode(n) { world.remove(n.root); n.root.traverse(o => { if (o.isMesh && o.material !== proxyMat && !Object.values(M).includes(o.material)) { if (n.kind === "key") { o.material.map?.dispose(); o.material.emissiveMap?.dispose(); } o.material.dispose(); } }); nodes.delete(n.id); }

  /* ---------- particles ---------- */
  const PMAX = 220, pPos = new Float32Array(PMAX * 3), pA = new Float32Array(PMAX * 2);
  const pg = new THREE.BufferGeometry(); pg.setAttribute("position", new THREE.BufferAttribute(pPos, 3)); pg.setAttribute("a", new THREE.BufferAttribute(pA, 2));
  const pMat = new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, blending: THREE.AdditiveBlending, uniforms: { uS: { value: 1 } },
    vertexShader: `attribute vec2 a; varying float vA; uniform float uS; void main(){ vec4 m=viewMatrix*vec4(position,1.); vA=a.y; gl_Position=projectionMatrix*m; gl_PointSize=a.x*uS/max(-m.z,.1); }`,
    fragmentShader: `varying float vA; void main(){ float d=length(gl_PointCoord-.5)*2.; float I=exp(-d*d*5.)*vA*2.2; gl_FragColor=vec4(vec3(I),1.); }`,
  });
  const points = new THREE.Points(pg, pMat); points.frustumCulled = false; points.renderOrder = 8; scene.add(points);
  const shard = new THREE.Mesh(new THREE.OctahedronGeometry(0.15, 0), M.silver.clone()); shard.scale.set(1, 1, 1); shard.visible = false; shard.material.emissive.setScalar(0.7); scene.add(shard);
  {
    const N = 240, p = new Float32Array(N * 3); for (let i = 0; i < N; i++) { p[i * 3] = (Math.random() - 0.5) * 34; p[i * 3 + 1] = (Math.random() - 0.4) * 16; p[i * 3 + 2] = (Math.random() - 0.6) * 24; }
    const g = new THREE.BufferGeometry(); g.setAttribute("position", new THREE.BufferAttribute(p, 3));
    const d = new THREE.Points(g, new THREE.PointsMaterial({ color: 0x6a6c70, size: 0.028, transparent: true, opacity: 0.6, depthWrite: false })); d.name = "dust"; scene.add(d);
  }

  /* temp cable while connecting */
  const wire = new THREE.Mesh(RIBBON, filamentMaterial()); wire.frustumCulled = false; wire.visible = false; wire.renderOrder = 5; wire.material.uniforms.uDash.value = 1; wire.material.uniforms.uSel.value = 1; scene.add(wire);

  /* ---------- post targets ---------- */
  const HF = { type: THREE.HalfFloatType, depthBuffer: false };
  const rtS = new THREE.WebGLRenderTarget(4, 4, { type: THREE.HalfFloatType, samples: 4 }); rtS.depthTexture = new THREE.DepthTexture(4, 4, THREE.UnsignedIntType);
  const rtH = new THREE.WebGLRenderTarget(4, 4, HF), rtQ = new THREE.WebGLRenderTarget(4, 4, HF), rtQ2 = new THREE.WebGLRenderTarget(4, 4, HF), rtM = new THREE.WebGLRenderTarget(4, 4);
  const fsScene = new THREE.Scene(), fsCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1), fsQuad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2)); fsQuad.frustumCulled = false; fsScene.add(fsQuad);
  const fsMat = (f, u) => new THREE.ShaderMaterial({ vertexShader: FS_V, fragmentShader: f, uniforms: u, depthTest: false, depthWrite: false });
  const mDown = fsMat(DOWN_F, { t: { value: null }, px: { value: new THREE.Vector2() }, uBright: { value: 1 } });
  const mBlur = fsMat(BLUR_F, { t: { value: null }, px: { value: new THREE.Vector2() } });
  const mComp = fsMat(COMP_F, {
    tS: { value: rtS.texture }, tH: { value: rtH.texture }, tQ: { value: rtQ.texture }, tD: { value: rtS.depthTexture }, tM: { value: rtM.texture }, uDof: { value: 0 }, uFocus: { value: 18 }, uRange: { value: 18 }, uNear: { value: 0.5 }, uFar: { value: 200 }, uExp: { value: 1.12 }, uFlash: { value: 0 },
    uRes: { value: new THREE.Vector2() }, uR: { value: Array.from({ length: 6 }, () => new THREE.Vector4()) },
  });
  const maskMat = new THREE.MeshBasicMaterial({ color: 0xffffff });
  const pass = (m, target) => { fsQuad.material = m; renderer.setRenderTarget(target); renderer.render(fsScene, fsCam); };

  /* ---------- state ---------- */
  let W = 1, H = 1, ratio = 1, maxRatio = 1.5, sel = null, focusHover = null, hover = null, ai = true, mode = 0, modeT = 0, reduced = !!cb.reduced, disposed = false, visible = true;
  let boot = reduced ? 9 : 0, booted = false, time = 0, shake = 0, flash = 0, dofT = 0, focus = 18, quietPulse = 3;
  const inset = { l: 0, r: 0, t: 0, b: 0 }, off = { x: 0, y: 0 };
  const cam = { th: -0.3, ph: 1.36, r: 24, tx: 1.6, ty: -0.9, tz: 0, vth: 0, vph: 0 }, goal = { ...cam };
  const mouse = { x: 0, y: 0, px: -999, py: -999, sx: 0, sy: 0, inside: false }, cursor = new V3(0, 0, 4);
  const pulses = []; let rects = [], glassEls = [], labels = new Map(), deckLabel = null;
  let bootN = 0, saved3 = null, userCam = false;
  const T1 = new V3(), T2 = new V3(), T3 = new V3(), T4 = new V3(), Q1 = new THREE.Quaternion(), Q2 = new THREE.Quaternion(), E1 = new THREE.Euler();
  const ray = new THREE.Raycaster(), plane = new THREE.Plane();

  /* ---------- camera ---------- */
  function place() {
    const fov = lerp(36, 9, modeT), k = Math.tan((18 * Math.PI) / 180) / Math.tan((fov * Math.PI) / 360);
    const par = reduced ? 0 : (1 - modeT) * (drag ? 0.2 : 1);
    const th = lerp(cam.th, 0, modeT) - mouse.sx * 0.045 * par, ph = lerp(cam.ph, Math.PI / 2, modeT) - mouse.sy * 0.03 * par;
    const bd = boot < 1.8 ? lerp(0.62, 1, smooth(boot / 1.75)) : 1; const r = cam.r * k * bd;
    lens.value = 1 / k; camera.fov = fov; camera.far = 200 * k; camera.near = Math.max(0.5, r * 0.06);
    camera.position.set(cam.tx + Math.sin(ph) * Math.sin(th) * r, cam.ty + Math.cos(ph) * r, cam.tz + Math.sin(ph) * Math.cos(th) * r);
    if (shake > 0.001) { camera.position.x += Math.sin(time * 71) * shake * 0.1; camera.position.y += Math.cos(time * 83) * shake * 0.1; }
    camera.lookAt(cam.tx, cam.ty, cam.tz);
    camera.setViewOffset(W, H, off.x, off.y, W, H); camera.updateMatrixWorld();
    mComp.uniforms.uNear.value = camera.near; mComp.uniforms.uFar.value = camera.far; mComp.uniforms.uRange.value = cam.r; return r;
  }
  const bounds = () => {
    const b = new THREE.Box3(); nodes.forEach(n => { const h = n.home[mode]; b.expandByPoint(T1.set(h.x - n.half.x - 0.3, h.y - n.half.y - 0.6, h.z)); b.expandByPoint(T1.set(h.x + n.half.x + 0.3, h.y + n.half.y + 0.2, h.z)); });
    b.expandByPoint(T1.set(-4.5, DECK_Y - (mode ? 3.1 : 2), 0)); b.expandByPoint(T1.set(8.3, 0, 0)); return b;
  };
  function fit(reset = true) {
    userCam = false; const b = bounds(), c = b.getCenter(new V3()), s = b.getSize(new V3());
    const fw = Math.max(240, W - inset.l - inset.r - 24), fh = Math.max(200, H - inset.t - inset.b - 16), t = Math.tan((18 * Math.PI) / 180);
    const r = Math.max((s.y / 2 / t) * (H / fh), (s.x / 2 / t) * (H / fw)) + (mode ? 0 : 1.2);
    Object.assign(goal, { tx: c.x, ty: c.y, tz: 0, r: clamp(r, 6, 60) }); if (reset && !mode) { goal.th = -0.3; goal.ph = 1.36; }
  }
  function fly(id) {
    const n = nodes.get(id); if (!n) return; userCam = true; const h = n.home[mode];
    Object.assign(goal, { tx: h.x, ty: h.y - (isSealed(n.kind) ? 0.1 : 0.1), tz: h.z, r: n.kind === "core" ? 11 : 7.6 });
    if (!mode) { goal.th = clamp(goal.th, -0.5, 0.5); goal.ph = clamp(goal.ph, 1.15, 1.5); }
  }

  /* ---------- data ---------- */
  function relayout(fresh) {
    const cnt = {}, tot = {}; nodes.forEach(n => { const g = isSealed(n.kind) ? "sealed" : n.kind; tot[g] = (tot[g] || 0) + 1; });
    nodes.forEach(n => {
      const g = isSealed(n.kind) ? "sealed" : n.kind, i = cnt[g] || 0; cnt[g] = i + 1;
      if (n.keep) { n.home[0].fromArray(n.keep.a); n.home[1].fromArray(n.keep.b); n.placed = true; n.keep = null; limitBoth(n); } else if (!n.placed) { const s = slot(g, i, tot[g], tot.key); n.home[0].copy(s.a); n.home[1].copy(s.b); }
      if (fresh.includes(n)) { n.pos.copy(n.home[mode]); n.idx = i; }
    });
  }
  function setData(ns, ls) {
    const fresh = []; const ids = new Set(ns.map(n => n.id));
    [...nodes.values()].forEach(n => { if (!ids.has(n.id)) removeNode(n); });
    ns.forEach(d => {
      const n = nodes.get(d.id);
      if (!n) { const x = buildNode(d); x.grow = booted ? 0 : 1; nodes.set(d.id, x); fresh.push(x); }
      else if (n.name !== d.name || n.masked !== d.masked) { n.name = d.name; n.masked = d.masked; paint(n); }
    });
    relayout(fresh);
    const lk = new Set(ls.map(l => l.a + ">" + l.b));
    [...links].forEach(([k, l]) => { if (!lk.has(k)) { scene.remove(l.mesh); l.mesh.material.dispose(); links.delete(k); } });
    ls.forEach(({ a, b }) => {
      const k = a + ">" + b; if (links.has(k)) return;
      const mesh = new THREE.Mesh(RIBBON, filamentMaterial()); mesh.frustumCulled = false; mesh.renderOrder = 2; scene.add(mesh);
      const m = nodes.get(a), n = nodes.get(b);
      links.set(k, { a, b, mesh, p: [new V3(), new V3(), new V3(), new V3()], v1: new V3(), v2: new V3(), init: true, reveal: booted && !justConnected ? 0 : booted ? 1 : 0, pow: ai ? 1 : 0, sel: 0, order: m && n ? { tool: 0, core: 1, key: 2 }[m.kind] : 0 });
    });
    justConnected = false;
  }
  let justConnected = false;

  /* ---------- pointer ---------- */
  let drag = null; const ptrs = new Map(); let pinch = 0, lastTap = { t: 0, id: null };
  const setRay = (x, y) => { ray.setFromCamera(T4.set((x / W) * 2 - 1, -(y / H) * 2 + 1, 0), camera); return ray; };
  const project = (v, o) => { o.copy(v).project(camera); o.x = (o.x * 0.5 + 0.5) * W; o.y = (-o.y * 0.5 + 0.5) * H; return o; };
  function pick(x, y) { setRay(x, y); const hits = ray.intersectObjects([...nodes.values()].map(n => n.proxy), false); return hits.length ? nodes.get(hits[0].object.userData.id) : null; }
  function pickPort(x, y, rad = 17) {
    let best = null, bd = rad; nodes.forEach(n => { for (const s in n.ports) { n.ports[s].g.getWorldPosition(T1); project(T1, T2); const d = Math.hypot(T2.x - x, T2.y - y); if (d < bd) { bd = d; best = { n, s }; } } }); return best;
  }
  const onPlane = (x, y, through, o) => { camera.getWorldDirection(T3); plane.setFromNormalAndCoplanarPoint(T3, through); setRay(x, y); return ray.ray.intersectPlane(plane, o) || o.copy(through); };
  const loc = e => { const r = canvas.getBoundingClientRect(); return [((e.clientX - r.left) * W) / (r.width || W), ((e.clientY - r.top) * H) / (r.height || H)]; };

  on(canvas, "contextmenu", e => e.preventDefault());
  on(canvas, "pointerdown", e => {
    const [x, y] = loc(e); if (!booted) { skip(); return; }
    canvas.setPointerCapture?.(e.pointerId); ptrs.set(e.pointerId, [x, y]);
    if (ptrs.size === 2) { drag = null; const p = [...ptrs.values()]; pinch = Math.hypot(p[0][0] - p[1][0], p[0][1] - p[1][1]); return; }
    goal.vth = goal.vph = 0; cam.vth = cam.vph = 0;
    if (e.button === 2 || e.button === 1) { drag = { type: "pan", x, y }; return; }
    const port = pickPort(x, y);
    if (port) { drag = { type: "wire", from: port.n, side: port.s, x, y, to: null, end: port.n.ports[port.s].g.getWorldPosition(new V3()) }; wire.visible = true; return; }
    const again = performance.now() - lastTap.t < 380 && Math.hypot(x - lastTap.x, y - lastTap.y) < 8 ? nodes.get(lastTap.id) : null; const n = again || pick(x, y);
    if (n) { const p = onPlane(x, y, n.pos, new V3()); drag = { type: "node", n, x, y, moved: false, d: p.sub(n.pos), through: n.pos.clone() }; }
    else drag = { type: mode ? "pan" : "orbit", x, y, empty: true, moved: false };
  });
  on(canvas, "pointermove", e => {
    const [x, y] = loc(e); mouse.px = x; mouse.py = y; mouse.x = (x / W) * 2 - 1; mouse.y = (y / H) * 2 - 1; mouse.inside = true;
    if (ptrs.has(e.pointerId)) ptrs.set(e.pointerId, [x, y]);
    if (ptrs.size === 2) { const p = [...ptrs.values()], d = Math.hypot(p[0][0] - p[1][0], p[0][1] - p[1][1]); if (pinch) goal.r = clamp((goal.r * pinch) / d, 5, 60); pinch = d; return; }
    if (!drag) return; const dx = x - drag.x, dy = y - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 4) return; drag.moved = true; if (drag.type === "orbit" || drag.type === "pan") userCam = true; drag.x = x; drag.y = y;
    if (drag.type === "orbit") { goal.th -= dx * 0.0055; goal.ph = clamp(goal.ph - dy * 0.0045, 0.3, 2.0); goal.vth = -dx * 0.0055; goal.vph = -dy * 0.0045; goal.vt = time; }
    else if (drag.type === "pan") {
      const s = (2 * goal.r * Math.tan((18 * Math.PI) / 180)) / H; T1.setFromMatrixColumn(camera.matrixWorld, 0); T2.setFromMatrixColumn(camera.matrixWorld, 1);
      goal.tx = clamp(goal.tx - T1.x * dx * s + T2.x * dy * s, -10, 14); goal.ty = clamp(goal.ty - T1.y * dx * s + T2.y * dy * s, -9, 7); goal.tz = clamp(goal.tz - T1.z * dx * s + T2.z * dy * s, -8, 8);
    }
  });
  const up = e => {
    ptrs.delete(e.pointerId); pinch = 0; const d = drag; drag = null; if (!d) return;
    if (d.type === "wire") {
      wire.visible = false; nodes.forEach(n => (n.val = 0));
      if (d.to) { justConnected = true; const o = { tool: 0, core: 1, key: 2, site: 3 }, [a, b] = o[d.from.kind] < o[d.to.kind] ? [d.from, d.to] : [d.to, d.from]; d.to.hit = 1; cb.onConnect(a.id, b.id); }
      else if (d.moved) { if (d.sealed) deckFx.flare = 1.4; cb.onReject(d.sealed ? "sealed" : d.bad ? "pair" : "empty", d.from.kind, d.bad); }
      return;
    }
    if (e.type === "pointercancel") return;
    if (d.type === "node") {
      if (d.moved) { const h = d.n.home[mode], c = 0.16; if (!reduced) h.set(h.x + clamp(d.n.vel.x * c, -2, 2), h.y + clamp(d.n.vel.y * c, -2, 2), h.z + clamp(d.n.vel.z * c, -2, 2)); limit(d.n); d.n.placed = true; cb.onMoved(); return; }
      const now = performance.now(); if (lastTap.id === d.n.id && now - lastTap.t < 380) { cb.onSelect(d.n.id); fly(d.n.id); lastTap.t = 0; return; }
      lastTap = { t: now, id: d.n.id, x: d.x, y: d.y }; cb.onSelect(d.n.id);
    } else if (d.type === "orbit") { if (!d.moved) cb.onSelect(null); else if (!reduced && time - (goal.vt || 0) < 0.06) { cam.vth = clamp(goal.vth, -0.06, 0.06); cam.vph = clamp(goal.vph, -0.04, 0.04); } }
    else if (d.empty && !d.moved) cb.onSelect(null);
  };
  on(canvas, "pointerup", up); on(canvas, "pointercancel", up);
  on(canvas, "pointerleave", () => { mouse.inside = false; if (!drag) hover = null; });
  on(canvas, "wheel", e => { e.preventDefault(); zoom(Math.exp(clamp(e.deltaY * (e.deltaMode ? 30 : 1), -240, 240) * 0.0011)); }, { passive: false });
  function zoom(f) { userCam = true; goal.r = clamp(goal.r * f, 5, 60); }
  function limitBoth(n) { const m = mode; for (mode of [0, 1]) limit(n); mode = m; }
  function limit(n) {
    const h = n.home[mode], s = isSealed(n.kind);
    if (s) { h.x = clamp(h.x, 1.9 - 5, 1.9 + 5); const z = mode ? 0.9 : clamp(h.z, -0.9, 0.9); h.z = z; h.y = mode ? clamp(h.y, DECK_Y - 1, DECK_Y + 1) : DECK_Y + 0.62; }
    else { h.x = clamp(h.x, -12, 15); h.y = clamp(h.y, NET_FLOOR + n.half.y, 7); h.z = clamp(h.z, -7, 7); }
  }

  /* ---------- pulses ---------- */
  function routes() {
    const r = [], L = [...links.values()]; L.filter(l => nodes.get(l.a)?.kind === "tool").forEach(t => L.filter(l => l.a === t.b).forEach(k => L.filter(l => l.a === k.b).forEach(s => r.push([t.a, k.b, s.b])))); return r;
  }
  function pulse(tool, keyId, site, say) {
    const c = [...nodes.values()].find(n => n.kind === "core"); if (!c || !ai) return false;
    const known = links.has(tool + ">" + c.id), seg = [known ? links.get(tool + ">" + c.id) : null, links.get(c.id + ">" + keyId), links.get(keyId + ">" + site)]; if (!seg[1] || !seg[2]) return false;
    if (say) { pulses.length = 0; } else if (pulses.length) return false;
    pulses.push({ seg, ids: [known ? tool : c.id, c.id, keyId, site], t: known ? 0 : 0.3, say, phase: -1, dur: reduced ? 2.4 : 2.7, rnd: Array.from({ length: 34 }, () => [Math.random(), Math.random() * 6.28, Math.random()]) }); return true;
  }

  /* ---------- frame ---------- */
  function skip() { if (booted) return; boot = 9; finishBoot(true); }
  function finishBoot(s) { booted = true; links.forEach(l => (l.reveal = 1)); cb.onBooted(!!s); }
  const stage = (a, b) => outBack((boot - a) / (b - a));

  function stepNode(n, dt) {
    const h = n.home[mode], s = isSealed(n.kind);
    if (drag?.type === "node" && drag.n === n && drag.moved) { onPlane(mouse.px, mouse.py, drag.through, T1).sub(drag.d); h.copy(T1); limit(n); }
    T1.copy(h);
    if (!reduced && !mode) { if (n.kind === "tool") { T1.x += Math.sin(time * 0.22 + n.idx * 2.6) * 0.32; T1.z += Math.cos(time * 0.22 + n.idx * 2.6) * 0.5; } if (!s) T1.y += Math.sin(time * 0.55 + n.seed) * 0.05; }
    if (reduced) { n.pos.copy(T1); n.vel.set(0, 0, 0); }
    else {
      const held = drag?.type === "node" && drag.n === n, K = held ? 210 : 62, D = held ? 23 : 12.5, st = 2; for (let i = 0; i < st; i++) { const e = dt / st; n.vel.x += ((T1.x - n.pos.x) * K - n.vel.x * D) * e; n.vel.y += ((T1.y - n.pos.y) * K - n.vel.y * D) * e; n.vel.z += ((T1.z - n.pos.z) * K - n.vel.z * D) * e; n.pos.addScaledVector(n.vel, e); }
    }
    n.root.position.copy(n.pos);
    n.tilt.x = damp(n.tilt.x, clamp(n.vel.y * 0.045, -0.4, 0.4), 9, dt); n.tilt.y = damp(n.tilt.y, clamp(n.vel.x * 0.045, -0.45, 0.45), 9, dt);
    n.hov = damp(n.hov, hover === n || focusHover === n.id ? 1 : 0, 12, dt); n.sel = damp(n.sel, sel === n.id ? 1 : 0, 10, dt); n.hit = Math.max(0, n.hit - dt * 1.1); n.grow = Math.min(1, n.grow + dt * 1.8);
    /* text always turns to the camera, with a small resting angle so the metal stays an object */
    const lead = 1 - modeT; E1.set(n.tilt.x + (n.kind === "key" ? 0.05 : 0) * lead, n.tilt.y + (n.kind === "key" ? -0.2 : n.kind === "site" ? -0.42 : isSealed(n.kind) ? -0.14 : 0) * lead * (1 - n.sel * 0.6), -n.tilt.y * 0.25);
    if (n.kind === "core") { E1.y += -0.12 * lead; Q1.identity().slerp(camera.quaternion, 0.75); } else if (n.kind === "tool") Q1.identity(); else Q1.copy(camera.quaternion);
    n.body.quaternion.copy(Q1).multiply(Q2.setFromEuler(E1));
    const at = { core: 0, tool: 0.75, key: 0.95 + (n.idx || 0) * 0.07, site: 1.15 + (n.idx || 0) * 0.06 }[n.kind] ?? 1.05;
    const g = n.kind === "core" ? 1 : boot < 2.4 ? Math.max(0.0001, stage(at, at + 0.45)) : Math.max(0.0001, outBack(n.grow)); n.body.scale.setScalar(g * (1 + n.val * 0.05 + n.hov * 0.015)); 
    /* ports ride with the plate so the cable always meets the metal */
    let pg_ = 1; for (const k in n.ports) {
      const p = n.ports[k]; const base = (p.base ||= p.g.position.clone()); T2.copy(base); if (n.kind !== "tool") T2.applyQuaternion(n.kind === "core" ? Q1 : n.body.quaternion); p.g.position.copy(T2); if (n.kind === "core") pg_ = boot < 2.4 ? Math.max(0.001, stage(0.95, 1.3)) : 1; else { pg_ = g; p.g.position.multiplyScalar(g); } p.g.quaternion.copy(camera.quaternion);
      const act = !drag ? 0 : drag.type === "wire" && (drag.from === n ? drag.side === k : drag.to === n && k === drag.toSide) ? 1 : n.val * 0.6; p.hot = damp(p.hot, Math.max(act, portHover && portHover.n === n && portHover.s === k ? 1 : 0), 14, dt);
      p.g.scale.setScalar(pg_ * (1 + p.hot * 0.9)); p.dot.material.color.setScalar(ai ? 0.6 + p.hot * 2 + n.sel * 0.4 : 0.05 + p.hot);
    }
    const pw = n.kind === "core" ? 1 : aiPow;
    if (n.face) { if (n.kind === "key") n.face.material.color.setScalar(1 - 0.8 * (n.lab || 0)); n.face.material.emissiveIntensity = (1 - (n.lab || 0)) * (0.8 + n.hov * 0.35 + n.sel * 0.25 + n.hit * 0.5); const e = Math.max(n.sel, n.val, n.hov * 0.35, n.hit); n.edge.material.color.setScalar(e * 1.1); n.edge.visible = e > 0.02; }
    if (n.glass) { n.glass.uniforms.uHot.value = n.sel * 0.35 + n.hov * 0.18 + n.val * 0.5 + n.hit * 0.35; n.edgeLine.material.opacity = 0.3 + 0.25 * pw + n.sel * 0.45; n.wick.material.color.setScalar(0.04 + pw * (0.75 + n.hit * 3)); if (!reduced) n.spin.rotation.y = time * 0.16 + n.idx * 1.3; else n.spin.rotation.y = 0.5 + n.idx; }
    if (n.portal) { n.portal.uniforms.uT.value = reduced ? 0 : time; n.portal.uniforms.uP.value = 0.12 + pw * (0.88 + n.sel * 0.9 + n.hov * 0.5 + n.val); n.portal.uniforms.uHit.value = n.hit; if (!reduced) n.ringG.rotation.z = time * 0.05 * (n.idx % 2 ? 1 : -1); }
    if (n.core) stepCore(n, dt);
  }
  let aiPow = 1, portHover = null;
  function stepCore(n, dt) {
    const c = n.core, tgt = ai ? 0 : 1;
    if (reduced) { c.close = tgt; c.vel = 0; } else {
      const K = ai ? 40 : 520, D = ai ? 11 : 30; const pre = c.close; for (let i = 0; i < 2; i++) { c.vel += ((tgt - c.close) * K - c.vel * D) * dt * 0.5; c.close += c.vel * dt * 0.5; }
      if (!ai && pre < 1 && c.close >= 1 && !c.slam) { c.slam = true; shake = 1; } if (ai) c.slam = false;
    }
    const k = c.close, kc = clamp(k, 0, 1.06); if (!reduced) c.spin += dt * (1 - clamp(k, 0, 1)) * (1 + n.hit * 5 + n.hov * 0.6);
    c.rings.forEach((r, i) => {
      const b = boot < 1.6 ? stage(0.2 + (2 - i) * 0.17, 0.85 + (2 - i) * 0.2) : 1, inv = 1 - b;
      r.tiltG.rotation.set(r.tilt[0] * (1 - kc) + inv * 2.4 * (i % 2 ? -1 : 1), r.tilt[1] * (1 - kc) + inv * 1.6, 0); r.tiltG.position.z = inv * r.from; r.tiltG.scale.setScalar(Math.max(0.001, 0.25 + 0.75 * b)); r.tiltG.visible = boot > 0.2 + (2 - i) * 0.17;
      const snap = Math.round((c.spin * r.sp) / (Math.PI / 12)) * (Math.PI / 12); r.spin.rotation.z = lerp(c.spin * r.sp + inv * 3, snap, clamp(k, 0, 1));
    });
    const o = boot < 1 ? stage(0.05, 0.6) : 1; c.orb.scale.setScalar(Math.max(0.001, o * (1 - 0.88 * clamp(k, 0, 1))));
    c.inner.rotation.set(c.spin * 0.2, c.spin * 0.31, 0); c.cage.rotation.set(1.2 + c.spin * 0.25, c.spin * 0.2, 0); c.cage2.rotation.set(-0.4, 1.1 - c.spin * 0.3, 0);
    c.light = damp(c.light, ai ? 1 : 0, ai ? 3 : 16, dt); const br = reduced ? 1 : 0.94 + 0.06 * Math.sin(time * 1.1), L = c.light * br * (boot < 0.5 ? smooth(boot / 0.4) : 1);
    c.lamp.material.color.setScalar(0.02 + L * (2.3 + n.hit * 2.2)); coreLight.position.copy(n.pos); coreLight.intensity = L * 24 + n.hit * 16; c.glassMat.uniforms.uHot.value = n.sel * 0.3 + n.hov * 0.12 + n.val * 0.4 + n.hit * 0.25;
    const red = clamp(k, 0, 1); c.seamMat.color.setRGB(lerp(0.7 + n.sel, 2.3, red) * (boot < 1.2 ? smooth(boot) : 1), lerp(0.7 + n.sel, 0.07, red), lerp(0.7 + n.sel, 0.09, red));
    c.blades.forEach(({ b, side }, i) => {
      const bo = boot < 1.3 ? stage(0.45 + (i % 6) * 0.04, 0.95 + (i % 6) * 0.04) : 1, op = 1 - kc; b.scale.set(lerp(1, 0.17, op) * bo + 0.001, lerp(1, 0.34, op) * bo + 0.001, lerp(1, 0.7, op) * bo + 0.001);
      b.position.set(op * 0.86, 0, side * lerp(0.16, 0.1, op) - (side < 0 ? 0.12 : 0));
    });
  }
  function stepLink(l, dt) {
    const a = nodes.get(l.a), b = nodes.get(l.b); if (!a || !b) return; const p = l.p;
    (a.ports.r || a.ports.l).g.getWorldPosition(p[0]); (b.ports.l || b.ports.r).g.getWorldPosition(p[3]);
    const d = p[0].distanceTo(p[3]), sag = Math.min(0.55, d * 0.07) * (1 - modeT);
    const dx = Math.max(0.5, Math.abs(p[3].x - p[0].x) * 0.42);
    T1.copy(p[0]); T1.x += dx; T1.y -= sag; T2.copy(p[3]); T2.x -= dx; T2.y -= sag;
    if (l.init || reduced) { p[1].copy(T1); p[2].copy(T2); l.init = false; }
    else { const K = 70, D = 7.5; for (const [q, v, t] of [[p[1], l.v1, T1], [p[2], l.v2, T2]]) { v.x += ((t.x - q.x) * K - v.x * D) * dt; v.y += ((t.y - q.y) * K - v.y * D) * dt; v.z += ((t.z - q.z) * K - v.z * D) * dt; q.addScaledVector(v, dt); } }
    const u = l.mesh.material.uniforms; u.p0.value = p[0]; u.p1.value = p[1]; u.p2.value = p[2]; u.p3.value = p[3];
    const wave = ai ? 5 : 14 - l.order * 3; l.pow = damp(l.pow, ai ? 1 : 0, wave, dt); u.uPow.value = l.pow;
    const on_ = sel && chain.has(l) ? 1 : 0; l.sel = damp(l.sel, on_, 10, dt); u.uSel.value = l.sel;
    if (boot < 2.4) l.reveal = smooth((boot - 1.1 - l.order * 0.14) / 0.42); else l.reveal = Math.min(1, l.reveal + dt * 2.6); u.uReveal.value = l.reveal; u.uPulse.value = -1; u.uPAmp.value = 0;
  }
  const chain = new Set(), near = new Set();
  function rechain() {
    chain.clear(); near.clear(); if (!sel) return; const s = nodes.get(sel); if (!s) return;
    const fwd = (id, stop) => links.forEach(l => { if (l.a === id) { chain.add(l); near.add(l.b); if (!stop) fwd(l.b); } }), back = id => links.forEach(l => { if (l.b === id) { chain.add(l); near.add(l.a); back(l.a); } });
    if (s.kind === "tool") links.forEach(l => { if (l.a === sel) { chain.add(l); near.add(l.b); fwd(l.b); } }); else { fwd(sel); back(sel); }
  }
  function stepPulses(dt) {
    let k = 0; shard.visible = false;
    for (const p of pulses) {
      p.t += dt / p.dur; const t = p.t, lens = [0.27, 0.27, 0.27], gap = 0.095, starts = [0, 0.27 + gap, 0.54 + gap * 2];
      const ph = t < 0.27 ? 0 : t < starts[1] ? 1 : t < starts[2] ? 2 : t < 1 ? 3 : 4;
      if (ph !== p.phase) { p.phase = ph; const n = nodes.get(p.ids[ph === 0 ? 0 : ph === 1 ? 1 : ph === 2 ? 1 : ph === 3 ? 2 : 3]); if (n) n.hit = ph === 0 ? 0.5 : 1; if (p.say) cb.onPhase(ph, p.ids); }
      for (let s = 0; s < 3; s++) {
        if (!p.seg[s]) continue;
        const u = p.seg[s].mesh.material.uniforms, q = (t - starts[s]) / lens[s];
        if (reduced) { if (t < 1 && t > starts[s]) { u.uSel.value = 1; } continue; }
        const q2 = q * q * (3 - 2 * clamp(q, 0, 1));
        if (q > 0 && q < 1.15) { u.uPulse.value = q < 1 ? q2 : 1; u.uPAmp.value = (s === 2 ? 1.1 : s === 1 ? 0.55 : 0.4) * (q > 1 ? 1 - (q - 1) / 0.15 : 1); }
        for (let i = 0; i < p.rnd.length && k < PMAX; i++) {
          const [r1, r2, r3] = p.rnd[i], qi = (t - starts[s] - r1 * 0.055) / lens[s]; if (qi <= 0 || qi >= 1) continue;
          const e = qi * qi * (3 - 2 * qi); bez(p.seg[s].p, e, T1); const sp = Math.sin(qi * Math.PI) * (s === 2 ? 0.1 : 0.17) * (0.4 + r3); T1.x += Math.cos(r2 + qi * 7) * sp * 0.4; T1.y += Math.sin(r2 + qi * 7) * sp; T1.z += Math.cos(r2 + qi * 7) * sp;
          pPos.set([T1.x, T1.y, T1.z], k * 3); pA[k * 2] = (s === 2 ? 0.2 : 0.12) * (0.6 + r3 * 0.8); pA[k * 2 + 1] = (s === 2 ? 1.5 : 0.75) * Math.min(1, Math.sin(qi * Math.PI) * 3); k++;
        }
        /* the key itself only ever exists on the last stretch */
        if (s === 2 && q > 0 && q < 1) { bez(p.seg[2].p, q2, shard.position); shard.visible = true; shard.rotation.set(time * 3, time * 4, 0); shard.scale.setScalar(Math.min(1, Math.sin(q * Math.PI) * 2.5)); }
      }
      if (t >= 1.02) p.dead = true;
    }
    for (let i = pulses.length - 1; i >= 0; i--) if (pulses[i].dead) pulses.splice(i, 1);
    pg.setDrawRange(0, k); if (k) { pg.attributes.position.needsUpdate = true; pg.attributes.a.needsUpdate = true; }
  }
  function stepWire(dt) {
    if (drag?.type !== "wire") return; const f = drag.from, sp = f.ports[drag.side].g.getWorldPosition(T1).clone();
    let best = null, bd = 84; drag.bad = null;
    nodes.forEach(n => {
      const ok = n !== f && validPair(f.kind, n.kind) && !links.has(f.id + ">" + n.id) && !links.has(n.id + ">" + f.id); n.val = damp(n.val, ok ? 0.55 : 0, 12, dt); if (n === f) return;
      project(n.pos, T2); const px = H / (2 * Math.tan((18 * Math.PI) / 180) * cam.r), hx = n.half.x * px, hy = n.half.y * px, d = Math.hypot(Math.max(0, Math.abs(T2.x - mouse.px) - hx), Math.max(0, Math.abs(T2.y - mouse.py) - hy));
      if (ok && d < bd) { bd = d; best = n; } if (!ok && d < 4) drag.bad = n.kind;
    });
    if (best) { best.val = damp(best.val, 1, 20, dt); if (drag.to !== best) best.hit = Math.max(best.hit, 0.35); }
    drag.to = best; const o = { tool: 0, core: 1, key: 2, site: 3 }; if (best) drag.toSide = o[f.kind] < o[best.kind] ? "l" : best.ports.r ? "r" : "l";
    if (best) best.ports[drag.toSide].g.getWorldPosition(T3).toArray(tmpA), T3.fromArray(tmpA); else onPlane(mouse.px, mouse.py, sp, T4b), T3.copy(T4b);
    project(T1.set(deck.position.x, DECK_Y + 1.9, 0), T2); setRay(mouse.px, mouse.py); const sealedHit = !best && ray.intersectObject(deckProxy, false).length > 0; drag.sealed = sealedHit; if (sealedHit) deckFx.flare = Math.max(deckFx.flare, 1);
    drag.end.lerp(T3, reduced ? 1 : 1 - Math.exp(-(best ? 26 : 34) * dt)); const u = wire.material.uniforms, dir = drag.side === "r" ? 1 : -1, dx = Math.max(0.4, Math.abs(drag.end.x - sp.x) * 0.42);
    u.p0.value.copy(sp); u.p3.value.copy(drag.end); u.p1.value.copy(sp).x += dx * dir; u.p2.value.copy(drag.end).x -= dx * dir; u.p1.value.y -= 0.35; u.p2.value.y -= 0.35; u.uDash.value = damp(u.uDash.value, best ? 0 : 1, 18, dt); u.uTime.value = reduced ? 0 : time; u.uPow.value = best ? 1.5 : 0.8;
    shieldMat.uniforms.uC.value.copy(drag.end);
  }
  const tmpA = [0, 0, 0], T4b = new V3();
  const deckProxy = new THREE.Mesh(new THREE.BoxGeometry(12.8, 2.6, 3.9), proxyMat); deckProxy.position.y = 0.6; deck.add(deckProxy);

  /* ---------- labels: plain text, upright and facing the reader from any side ---------- */
  function stepLabels(dt) {
    const px = H / (2 * Math.tan((camera.fov * Math.PI) / 360)); const list = [];
    labels.forEach((el, id) => {
      const n = nodes.get(id); if (!n) return; T1.copy(n.pos); T2.setFromMatrixColumn(camera.matrixWorld, 1); const dep = T3.copy(n.pos).sub(camera.position).dot(T4.set(0, 0, -1).applyQuaternion(camera.quaternion)); const s = px / Math.max(dep, 0.1);
      let show = 1; const engraved = !!n.face; if (engraved) { const blurred = dofT > 0.3 && sel !== id && !near.has(id); show = n.kind !== "key" || 0.33 * s < 12.5 || (blurred && 0.33 * s < 24) ? 1 : 0; if (n.kind === "key") n.lab = el._o || 0; }
      if (n.kind === "core") show = 1; T1.addScaledVector(T2, -(n.half.y + (n.kind === "core" ? 0.42 : 0.12))); if (n.kind === "key") T1.copy(n.pos); project(T1, T3); if (n.kind === "key") T3.y -= 14; if (dep < 0) show = 0;
      if (boot < 2) show *= smooth((boot - 1.3) / 0.4);
      const w = (el._w ||= el.offsetWidth || 90), h = (el._h ||= el.offsetHeight || 20);
      list.push({ el, x: T3.x, y: T3.y + 4, w, h, show, dep, id });
    });
    /* labels never pile up: important ones keep their place, the rest step down a little or stay in the list */
    const pr = L => (L.id === sel || near.has(L.id) || nodes.get(L.id).kind === "core" || hover?.id === L.id || focusHover === L.id ? 0 : 1);
    list.forEach(L => { L.pr = pr(L); L.x = clamp(L.x, L.w / 2 + 4, W - L.w / 2 - 4); }); list.sort((a, b) => a.pr - b.pr || a.y - b.y);
    const put = []; for (const L of list) { if (!L.show) continue; const y0 = L.y; for (const a of put) if (Math.abs(a.x - L.x) < (a.w + L.w) / 2 && L.y < a.y + a.h && L.y + L.h > a.y) L.y = a.y + a.h + 1; if (L.y - y0 > (L.pr ? 12 : 40)) { L.show = 0; L.y = y0; continue; } put.push(L); put.sort((a, b) => a.y - b.y); }
    for (const L of list) {
      const el = L.el, hid = rects.some(r => L.x + L.w / 2 > r[0] - 4 && L.x - L.w / 2 < r[0] + r[2] + 4 && L.y + L.h > r[1] - 2 && L.y < r[1] + r[3] + 2); const o = L.show && !hid ? 1 : 0;
      el._o = reduced ? o * L.show : damp(el._o ?? 0, o * L.show, 12, dt); el._dy = el._dy === undefined ? L.y : L.y; el.style.opacity = el._o.toFixed(2); el.style.visibility = el._o < 0.02 ? "hidden" : "visible";
      el.style.transform = `translate3d(${(L.x - L.w / 2).toFixed(1)}px,${L.y.toFixed(1)}px,0)`; const dim = sel && sel !== L.id && !near.has(L.id); if (el._d !== dim) { el._d = dim; el.style.color = dim ? "#a3a5aa" : "#f1f2f4"; }
    }
    if (deckLabel) {
      T1.set(0, modeT > 0.5 ? -1.02 : -0.95, 1.9); deck.localToWorld(T1); if (modeT > 0.5) T1.set(deck.position.x, deck.position.y - 2.15, 1); project(T1, T3); const w = (deckLabel._w ||= deckLabel.offsetWidth), h = deckLabel.offsetHeight || 20; const hid = (modeT < 0.5 && Math.abs(Math.sin(cam.th)) > 0.62) || (modeT < 0.5 && Math.cos(cam.th) < 0) || rects.some(r => T3.x + w / 2 > r[0] && T3.x - w / 2 < r[0] + r[2] && T3.y + h > r[1] && T3.y < r[1] + r[3]);
      deckLabel.style.transform = `translate3d(${(T3.x - w / 2).toFixed(1)}px,${T3.y.toFixed(1)}px,0)`; deckLabel.style.opacity = hid || boot < 1.6 ? 0 : 1;
    }
  }

  /* ---------- size, quality ---------- */
  function resize() {
    const w = canvas.clientWidth || canvas.parentElement.clientWidth, h = canvas.clientHeight || canvas.parentElement.clientHeight; if (!w || !h) return; const first = W === 1; W = w; H = h; camera.aspect = W / H; mComp.uniforms.uRes.value.set(W, H); applyRatio(); measure();
    if (!userCam) fit(false); if (first) snapCam();
  }
  const snapCam = () => { Object.assign(cam, { th: goal.th, ph: goal.ph, r: goal.r, tx: goal.tx, ty: goal.ty, tz: goal.tz }); off.x = offGoal().x; off.y = offGoal().y; };
  const offGoal = () => ({ x: -(inset.l - inset.r) / 2, y: -(inset.t - inset.b) / 2 });
  function applyRatio() {
    ratio = Math.min(maxRatio, window.devicePixelRatio || 1); renderer.setPixelRatio(ratio); renderer.setSize(W, H, false); const w = Math.max(2, Math.round(W * ratio)), h = Math.max(2, Math.round(H * ratio)); rtS.setSize(w, h); rtH.setSize(w >> 1, h >> 1); rtM.setSize(w >> 1, h >> 1); rtQ.setSize(w >> 2, h >> 2); rtQ2.setSize(w >> 2, h >> 2);
  }
  function measure() {
    const c = canvas.getBoundingClientRect(), k = c.width ? W / c.width : 1; rects = glassEls.map(e => { const r = e.getBoundingClientRect(); return [(r.left - c.left) * k, (r.top - c.top) * k, r.width * k, r.height * k]; }).filter(r => r[2] > 1);
    for (let i = 0; i < 6; i++) mComp.uniforms.uR.value[i].set(...(rects[i] || [0, 0, 0, 0]));
  }
  const ro = new ResizeObserver(resize); ro.observe(canvas);
  const gro = new ResizeObserver(() => measure());
  const io = new IntersectionObserver(e => (visible = e[e.length - 1].isIntersecting)); io.observe(canvas);
  const stats = { fps: 0, calls: 0, ratio: 0, cpu: 0 }; let slow = 0, fAcc = 0, fN = 0, last = 0;

  function mark(o, l) { o.traverse(c => { if (c.isMesh && c.material !== proxyMat) c.layers.enable(l); }); }
  function clear(o, l) { o.traverse(c => c.layers.disable(l)); }

  function frame(now) {
    if (disposed) return; const raw = (now - last) / 1000 || 0.016; last = now; if (!visible || !canvas.isConnected || document.hidden || W < 2) return; const dt = Math.min(raw, 0.033); time += dt; const c0 = performance.now();
    if (raw < 0.25) { fAcc += raw; fN++; if (fN >= 45) { const avg = fAcc / fN; stats.fps = Math.round(1 / avg); fAcc = fN = 0; if (booted && avg > 0.0195) { if (++slow >= 2 && maxRatio > 0.75) { maxRatio = Math.max(0.75, Math.min(maxRatio, ratio) * 0.85); slow = 0; applyRatio(); } } else slow = 0; } }
    if (!booted) { boot += Math.min(raw, ++bootN < 4 ? 0.03 : 2); if (boot >= 1.85) { boot = 9; finishBoot(false); } } 
    if (reduced && !booted) { boot = 9; finishBoot(false); }
    modeT = reduced ? mode : damp(modeT, mode, 5.5, dt); if (Math.abs(modeT - mode) < 0.0008) modeT = mode;
    cam.vth *= Math.exp(-3.2 * dt); cam.vph *= Math.exp(-3.2 * dt); goal.th += cam.vth * dt * 60; goal.ph = clamp(goal.ph + cam.vph * dt * 60, 0.3, 2.0);
    const ck = drag ? 16 : 5.2; for (const k of ["th", "ph", "r", "tx", "ty", "tz"]) cam[k] = reduced ? goal[k] : damp(cam[k], goal[k], ck, dt);
    const og = offGoal(); off.x = reduced ? og.x : damp(off.x, og.x, 5, dt); off.y = reduced ? og.y : damp(off.y, og.y, 5, dt);
    mouse.sx = damp(mouse.sx, mouse.inside ? mouse.x : 0, 4, dt); mouse.sy = damp(mouse.sy, mouse.inside ? mouse.y : 0, 4, dt); shake = Math.max(0, shake - dt * 3.4); flash = Math.max(0, flash - dt * 3);
    aiPow = damp(aiPow, ai ? 1 : 0, ai ? 4 : 12, dt);
    const camDist = place();
    if (!drag && mouse.inside) { portHover = pickPort(mouse.px, mouse.py); hover = portHover ? portHover.n : pick(mouse.px, mouse.py); }
    else if (!mouse.inside && !drag) portHover = null;
    canvas.style.cursor = drag ? (drag.type === "wire" ? "crosshair" : "grabbing") : portHover ? "crosshair" : hover ? "pointer" : "grab";
    setRay(mouse.inside ? mouse.px : W * 0.5, mouse.inside ? mouse.py : H * 0.3); T1.copy(ray.ray.direction).multiplyScalar(camDist - 2.6).add(ray.ray.origin); cursor.lerp(T1, reduced ? 1 : 1 - Math.exp(-6 * dt)); cursorLight.position.copy(cursor); cursorLight.intensity = 30 * (mouse.inside ? 1 : 0.35);
    nodes.forEach(n => stepNode(n, dt)); scene.updateMatrixWorld(); links.forEach(l => stepLink(l, dt)); stepPulses(dt); stepWire(dt);
    /* deck */
    deckFx.flare = Math.max(0, deckFx.flare - dt * 1.6); shieldMat.uniforms.uF.value = Math.min(1, deckFx.flare); deck.rotation.x = modeT * Math.PI * 0.5; deck.position.y = DECK_Y - modeT * 0.2; deck.position.z = -modeT * 0.6; roofRibs.visible = modeT < 0.5; const db = boot < 2.4 ? smooth((boot - 0.7) / 0.7) : 1; deck.position.y -= (1 - db) * 2.5; deck.visible = db > 0.01;
    room.visible = modeT < 0.6; if (!reduced) { w1.rotation.z = time * 0.006; w2.rotation.z = -time * 0.009; }
    if (cb.ambient && ai && booted && !reduced && !drag && !sel) { quietPulse -= dt; if (quietPulse <= 0) { quietPulse = 6.5; const r = routes(); if (r.length) pulse(...r[Math.floor(Math.random() * r.length)], false); } }
    pMat.uniforms.uS.value = (H * ratio) / Math.tan((camera.fov * Math.PI) / 360) * 0.5;
    /* focus */
    const s = sel && nodes.get(sel); dofT = reduced ? (s ? 1 : 0) : damp(dofT, s ? 1 : 0, 6, dt); if (s) focus = damp(focus, T1.copy(s.pos).sub(camera.position).length(), 8, dt); mComp.uniforms.uFocus.value = focus; mComp.uniforms.uDof.value = dofT * 0.8; mComp.uniforms.uRange.value = lerp(cam.r, cam.r * 4, modeT); mComp.uniforms.uFlash.value = flash;
    /* draw */
    renderer.info.reset(); renderer.setRenderTarget(rtS); renderer.setClearColor(0, 1); renderer.clear(); renderer.render(scene, camera);
    renderer.setRenderTarget(rtM); renderer.clear();
    if (s && dofT > 0.02) {
      const bg = scene.background; scene.background = null; mark(s.root, 1); near.forEach(id => { const n = nodes.get(id); if (n) mark(n.root, 2); }); chain.forEach(l => l.mesh.layers.enable(3));
      camera.layers.set(1); scene.overrideMaterial = maskMat; maskMat.color.setScalar(1); renderer.render(scene, camera); camera.layers.set(2); maskMat.color.setScalar(0.72); renderer.render(scene, camera); scene.overrideMaterial = null; camera.layers.set(3); renderer.render(scene, camera); camera.layers.set(0);
      clear(s.root, 1); near.forEach(id => { const n = nodes.get(id); if (n) clear(n.root, 2); }); chain.forEach(l => l.mesh.layers.disable(3)); scene.background = bg;
    }
    mDown.uniforms.t.value = rtS.texture; mDown.uniforms.px.value.set(1 / rtS.width, 1 / rtS.height); mDown.uniforms.uBright.value = 1; pass(mDown, rtH);
    mDown.uniforms.t.value = rtH.texture; mDown.uniforms.px.value.set(1 / rtH.width, 1 / rtH.height); mDown.uniforms.uBright.value = 0; pass(mDown, rtQ);
    for (let i = 0; i < 2; i++) { const q = i ? 2.1 : 1; mBlur.uniforms.t.value = rtQ.texture; mBlur.uniforms.px.value.set(q / rtQ.width, 0); pass(mBlur, rtQ2); mBlur.uniforms.t.value = rtQ2.texture; mBlur.uniforms.px.value.set(0, q / rtQ.height); pass(mBlur, rtQ); }
    pass(mComp, null); stats.calls = renderer.info.render.calls; stats.ratio = ratio;
    stepLabels(dt); stats.cpu = lerp(stats.cpu, performance.now() - c0, 0.05);
  }
  renderer.setAnimationLoop(frame);
  if (document.fonts?.load) Promise.all([document.fonts.load(`700 60px "B612"`), document.fonts.load(`700 60px "B612 Mono"`)]).then(() => { if (!disposed) { nodes.forEach(n => { if (n.kind === "key") paint(n); }); [...shared.keys()].forEach(k => { const same = [...nodes.values()].filter(n => n.kind === k); if (same.length) paint(same[0], true); same.slice(1).forEach(n => paint(n)); }); labels.forEach(e => (e._w = 0)); if (deckLabel) deckLabel._w = 0; } }).catch(() => {});

  resize();
  return {
    stats, nodes, links, cam, goal, renderer, tick: frame,
    screen(id) { const n = nodes.get(id); const r = project(n.pos, new V3()); const o = { x: r.x, y: r.y, ports: {} }; for (const k in n.ports) { const q = project(n.ports[k].g.getWorldPosition(new V3()), new V3()); o.ports[k] = [q.x, q.y]; } return o; },
    setData(n, l) { setData(n, l); rechain(); if (W > 2 && !booted) { fit(); snapCam(); } },
    bind(root, glassList) {
      labels = new Map(); root.querySelectorAll("[data-nid]").forEach(e => { e._w = e._h = 0; labels.set(e.getAttribute("data-nid"), e); }); deckLabel = root.querySelector("[data-deck]"); if (deckLabel) deckLabel._w = 0;
      gro.disconnect(); glassEls = [...glassList]; glassEls.forEach(e => gro.observe(e)); measure();
    },
    select(id) { sel = id; rechain(); }, focusItem(id) { focusHover = id; },
    fly, fit, zoom, pulse, skip, routes,
    busy() { return !!drag; }, is2d() { return mode === 1; },
    places() { const o = {}; nodes.forEach(n => { if (n.placed) o[n.id] = { a: n.home[0].toArray().map(v => +v.toFixed(2)), b: n.home[1].toArray().map(v => +v.toFixed(2)) }; }); return o; },
    tidy() { nodes.forEach(n => (n.placed = false)); relayout([]); fit(true); },
    setInsets(i) { Object.assign(inset, i); if (!userCam) fit(false); if (!booted) snapCam(); },
    setMode(m) { const v = m === "2d" ? 1 : 0; if (v === mode) return; if (v) saved3 = { th: goal.th, ph: goal.ph }; mode = v; if (!v && saved3) Object.assign(goal, saved3); fit(false); },
    setAI(v) { ai = v; pulses.length = 0; shard.visible = false; if (!v) flash = 0; },
    reject() { deckFx.flare = 1.4; const n = [...nodes.values()].find(x => isSealed(x.kind)); if (n) shieldMat.uniforms.uC.value.copy(n.pos); },
    setReduced(v) { reduced = v; },
    dispose() { disposed = true; renderer.setAnimationLoop(null); ro.disconnect(); gro.disconnect(); io.disconnect(); listeners.forEach(f => f()); scene.traverse(o => { o.geometry?.dispose(); }); [rtS, rtH, rtQ, rtQ2, rtM].forEach(r => r.dispose()); renderer.dispose(); },
  };
}
