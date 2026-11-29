// Plays the sessions of data.js the way Claude Code shows them: mountFork for the home page, mountSession for a
// rule's or capability's page. Where the two sessions part, they play side by side; the reader sends each prompt.
import { esc, EXTRA, ID, ITEMS, N, NF, TURNS } from "./data.js";
/* ---------- shared line renderer ---------- */
const plural=(n,w)=>`${n} ${w}${n===1?"":"s"}`;
const DIM=(t,s)=>({h:esc(t),c:"dim",s});
function html(l,o={}){const k=l.k?` data-k="${l.k}"`:"",co=o.num?`<span class="callout">${o.num}</span>`:"";
 if(l.diff)return `<div class="diff"${k}>${co}${l.diff.map(([n,m,t])=>`<div class="${m==="-"?"m":m==="+"?"p":""}"><span class="n">${n}</span><span>${m===" "?"":m}</span><span>${esc(t)}</span></div>`).join("")}</div>`;
 if(l.perm)return permHtml(l.perm,l.perm.pick,k,co);
 if(l.type!==undefined)return `<div class="r user"${k}>${co}${esc(l.type)}</div>`;
 return `<div class="r ${l.c||""}"${k}>${co}${l.h}</div>`;}
function permHtml(p,cur,k="",co=""){return `<div class="perm"${k}>${co}<span class="h">${esc(p.head||"Bash command")}</span>\n  ${esc(p.cmd)}\n<div class="why">${esc(p.why)}</div>Do you want to proceed?\n<span class="o${cur===1?" on":""}">${cur===1?"❯":" "} 1. Yes</span>\n<span class="o${cur===2?" on":""}">${cur===2?"❯":" "} 2. No, and tell Claude what to do differently (esc)</span></div>`;}
const real=(ls)=>ls.filter(l=>!l.spin&&!l.wait&&l.c!=="dim"&&!l.perm);
const isForge=(l)=>!!(l.flash||l.perm);
const isTool=(l)=>!l.c&&!l.type&&/class="tn"/.test(l.h||"");
const WEL=(cwd)=>`<div class="welcome"><b>✻</b> Welcome to Claude Code!\n\n  /help for help, /status for your current setup\n\n  cwd: ${cwd}</div>`;
const TERM=(id,title,inner,cls="")=>`<div class="win ${cls}" data-term="${id}"><div class="tb"><span class="dots"><span></span><span></span><span></span></span><span class="t">${esc(title)}</span></div><div class="scr">${inner}</div><div class="spin"></div><div class="inp"><span class="cur"></span></div><div class="foot">? for shortcuts</div></div>`;
const staticHtml=(ls)=>real(ls).map(l=>html(l)).join("");

/* ---------- the player: plays lines the way Claude Code shows them ---------- */
let RUN=0;
const sleep=(ms)=>new Promise((r)=>setTimeout(r,ms));
const REDUCE=!!(window.matchMedia&&window.matchMedia("(prefers-reduced-motion: reduce)").matches);
const follow=(scr)=>{if(scr)scr.scrollTop=scr.scrollHeight;};
function sinkOf(win,box){const scr=win.querySelector(".scr");return{scr,box:box||scr,spin:win.querySelector(".spin"),inp:win.querySelector(".inp"),add(h){(this.box).insertAdjacentHTML("beforeend",h);follow(this.scr);return this.box.lastElementChild;}};}
function spinner(el,my){let t=null,i=0,s0=0,verb="Working";const G="·✢✳✶✻✽✻✶✳✢";
 const draw=()=>{if(my!==RUN){clearInterval(t);return;}i++;el.innerHTML=`${G[i%G.length]} ${esc(verb)}… <span>(${Math.floor((Date.now()-s0)/1000)}s · esc to interrupt)</span>`;};
 return{start(v){if(v)verb=v;if(t)return;s0=Date.now();draw();t=setInterval(draw,120);},verb(v){verb=v;},stop(){clearInterval(t);t=null;el.innerHTML="";}};}
async function typeIn(inp,text,my){for(let i=1;i<=text.length;i+=2){if(my!==RUN)return;inp.innerHTML=esc(text.slice(0,i))+'<span class="cur"></span>';await sleep(16);}await sleep(350);inp.innerHTML='<span class="cur"></span>';}
const toolMs=(l)=>/>Bash</.test(l.h)?1300:/>Read</.test(l.h)?450:/>(Write|Update)</.test(l.h)?750:800;
/* hooks: a line that is called a hook, or a stop hook, shows up a beat after what triggered it */
const hookMs=(l)=>l.c==="stopfb"?900:/hook/.test(l.h||"")?500:0;
async function play(k,ls,my,o={}){const sp=spinner(k.spin,my),ok=()=>my===RUN;
 for(let j=0;j<ls.length;j++){const l=ls[j];if(!ok())return false;
  if(l.c==="dim")continue;
  if(l.wait){await sleep(l.wait);continue;}
  if(l.spin){sp.verb(l.spin);sp.start();await sleep(700);continue;}
  if(l.type!==undefined){sp.stop();if(o.typed){o.typed=false;k.inp.innerHTML='<span class="cur"></span>';}else await typeIn(k.inp,l.type,my);if(!ok())return false;k.add(html(l));sp.start(o.verb||"Working");await sleep(600);continue;}
  if(l.perm)continue;
  if(hookMs(l))await sleep(hookMs(l));if(!ok())return false;
  const el=k.add(html(l));if(o.onLine)o.onLine(l,el);
  if(isTool(l)){el.classList.add("running");const p=ls[j+1]&&ls[j+1].perm;
   if(p){await sleep(500);sp.stop();let box=k.add(permHtml(p,1));await sleep(1800);if(!ok())return false;
    if(p.pick===2){const tmp=document.createElement("div");tmp.innerHTML=permHtml(p,2);const nb=tmp.firstElementChild;box.replaceWith(nb);box=nb;await sleep(700);}
    await sleep(500);const row=box.parentElement&&box.parentElement.classList.contains("t")?box.parentElement:null;box.remove();if(row){row.nextElementSibling&&row.nextElementSibling.remove();row.remove();}sp.start();}
   await sleep(toolMs(l));el.classList.remove("running");continue;}
  await sleep(l.diff?400:l.c==="stopfb"||/hook/.test(l.h||"")?1600:/class="b w"/.test(l.h||"")?900:250);}
 sp.stop();return true;}
const toBottom=()=>document.querySelectorAll(".scr").forEach(follow);


const idOf=(l)=>{if(!(l.flash||l.perm))return null;const s=(l.h||"")+(l.perm?l.perm.why:"");const m=ID.find(([k])=>s.includes(k));return m?m[1]:null;};
/* each item's session: its landing turn, cut where another rule would speak */
function turnFor(it){const t=typeof it.turn==="string"?EXTRA[it.turn]:TURNS[it.turn];let f=t.frg,j=f.findIndex(l=>{const id=idOf(l);return id&&id!==it.id;});
 if(j>=0){while(j>0&&f[j-1].wait)j--;f=f.slice(0,j);}return {...t,frg:f,cwd:t.cwd||"~/shop"};}
const side=(t,c)=>c==="frg"?t.frg:t.nat.slips;
function fsplit(t){const ra=real(side(t,"nat")),rb=real(t.frg);let k=0;while(k<ra.length&&k<rb.length&&html(ra[k])===html(rb[k]))k++;return{shared:ra.slice(0,k),a:ra.slice(k),b:rb.slice(k),k};}
const ENDED='<div class="r ended">Turn ended.</div>';
const two=(sa,sb)=>`<div class="two"><div><h5>Claude Code</h5><div class="ln">${sa||ENDED}</div><div class="spin"></div></div><div><h5>With Forge</h5><div class="ln">${sb}</div><div class="spin"></div></div></div>`;
const turnHtml=(t)=>{const s=fsplit(t);return html({type:t.prompt})+s.shared.map(l=>html(l)).join("")+(s.a.length||s.b.length?two(s.a.map(l=>html(l)).join(""),s.b.map(l=>html(l)).join("")):"");};

/* ---------- mounts: the home-page fork, and one short session per rule or capability card ---------- */
const TOUCH = !!(window.matchMedia && window.matchMedia("(hover: none)").matches);
const KEY = () => (TOUCH ? "Tap to send" : "Press <kbd>Enter ↵</kbd> to send");
const termHtml = (title) =>
  `<div class="win"><div class="tb"><span class="dots"><span></span><span></span><span></span></span><span class="t">${esc(title)}</span></div><div class="scr"></div><div class="spin"></div><div class="inpwrap"><button type="button" class="hint" hidden></button><div class="inp"><span class="cur"></span></div></div><div class="foot">? for shortcuts</div></div>`;
const playSplit = async (win, scr, inp, t, my, onLine, typed) => {
  const s = fsplit(t);
  const a = side(t, "nat").filter((l) => !l.wait), b = t.frg.filter((l) => !l.wait);
  const cut = (ls) => { let seen = 0, j = 0; for (; j < ls.length && seen < s.k; j++) if (!ls[j].spin && ls[j].c !== "dim") seen++; return j; };
  scr.insertAdjacentHTML("beforeend", "<div></div>");
  if (!(await play(sinkOf(win, scr.lastElementChild), [{ type: t.prompt }, ...b.slice(0, cut(b))], my, { typed, onLine }))) return false;
  if (s.a.length || s.b.length) {
    scr.insertAdjacentHTML("beforeend", two(" ", " "));
    const [ca, cb] = scr.lastElementChild.children;
    const sk = (col) => ({ scr, box: col.querySelector(".ln"), spin: col.querySelector(".spin"), inp, add(h) { this.box.insertAdjacentHTML("beforeend", h); follow(scr); return this.box.lastElementChild; } });
    const ra = a.slice(cut(a)), rb = b.slice(cut(b));
    const v = ([...b.slice(0, cut(b))].reverse().find((l) => l.spin) || [...ra, ...rb].find((l) => l.spin) || {}).spin || "Working";
    const msp = spinner(win.querySelector(":scope>.spin"), my); msp.verb(v); msp.start();
    if (!ra.length) ca.querySelector(".ln").innerHTML = ENDED;
    await Promise.all([play(sk(ca), ra, my), play(sk(cb), rb, my, { onLine })]);
    msp.stop();
  }
  return my === RUN;
};

/* Enter goes to the player that is in view; only one plays at a time (starting one resets the other) */
const PLAYERS = [];
let ACTIVE = null;
const activate = (p) => { if (ACTIVE === p) return; ACTIVE = p; PLAYERS.forEach((q) => q.showHint(q === p)); };
const io = new IntersectionObserver((es) => {
  for (const e of es) { const p = PLAYERS.find((q) => q.root === e.target); if (!p) continue; p.visible = e.intersectionRatio; }
  const best = PLAYERS.filter((q) => q.visible > 0.5).sort((x, y) => y.visible - x.visible)[0];
  if (best && (!ACTIVE || !(ACTIVE.visible > 0.5) || ACTIVE.playing === false)) activate(best);
}, { threshold: [0, 0.25, 0.5, 0.75, 1] });
document.addEventListener("keydown", (e) => {
  if (e.key !== "Enter" || !ACTIVE || !ACTIVE.ready || e.target.closest("button,summary,a,input,textarea,select,[contenteditable]")) return;
  e.preventDefault(); ACTIVE.send();
});
const register = (p) => { PLAYERS.push(p); io.observe(p.root); p.root.addEventListener("pointerdown", () => activate(p)); };
const takeOver = (p) => { PLAYERS.forEach((q) => { if (q !== p && q.playing) q.reset(); }); activate(p); };

/* ---------- the home page: six requests, one afternoon ---------- */
const NOTE = new Map();
TURNS.forEach((t) => t.frg.forEach((l, j) => { const nx = t.frg[j + 1]; const id = idOf(nx && nx.perm && /class="tn"/.test(l.h || "") ? nx : l); if (id && !l.perm) NOTE.set(l, id); }));
const capNat = (t) => { const v = t.cap.nat; return typeof v === "string" ? v : v.slips; };
const slip = (t) => !!(t.tally.nat && (typeof t.tally.nat === "string" || t.tally.nat.slips));
const forkNote = (id) => { const n = NF[id]; return `<div class="note" data-e="${n.e}"><div class="h"><i></i>${esc(n.h)}</div><p>${esc(n.p)}</p><details><summary>How</summary><p>${esc(n.how)}</p><code>${esc(id)}</code></details></div>`; };
const forkWo = (t) => (slip(t) ? `<p class="wo"><b>Without Forge:</b> ${esc(capNat(t))}</p>` : "");

export function mountFork(root) {
  root.innerHTML = `<div class="rail"><div class="steps"></div></div><div class="stage">${termHtml("~/shop — claude")}<aside class="notes"></aside></div>`;
  const steps = root.querySelector(".steps"), win = root.querySelector(".win"), scr = root.querySelector(".scr"), notes = root.querySelector(".notes"), inp = root.querySelector(".inp"), hint = root.querySelector(".hint");
  let cur = -1, next = 0;
  const p = { root, ready: false, playing: false, visible: 0 };
  const rail = () => { steps.innerHTML = TURNS.map((t, i) => `<button type="button" data-i="${i}" class="${i < cur ? "done" : i === cur ? "now" : ""}"><b>${i + 1}</b><span>${esc(t.lab)}</span></button>`).join(""); };
  const upTo = (i) => { scr.innerHTML = `<div>${WEL("~/shop")}</div>` + TURNS.slice(0, i).map(turnHtml).join(""); follow(scr); };
  p.showHint = (on) => { hint.hidden = !(on && p.ready); };
  const offer = async (i, wait, my) => {
    p.ready = false; inp.classList.remove("ready"); hint.hidden = true;
    await sleep(REDUCE ? 0 : wait); if (my !== RUN) return;
    const again = i >= TURNS.length; next = again ? 0 : i; const text = TURNS[next].prompt;
    if (REDUCE) inp.innerHTML = esc(text) + '<span class="cur"></span>';
    else for (let j = 1; j <= text.length; j += 2) { if (my !== RUN) return; inp.innerHTML = esc(text.slice(0, j)) + '<span class="cur"></span>'; await sleep(22); }
    if (my !== RUN) return;
    p.ready = true; p.playing = false; inp.classList.add("ready");
    hint.innerHTML = (again ? "Start the afternoon again: " : "") + KEY(); p.showHint(ACTIVE === p);
  };
  const playTurn = async (i, typed) => {
    const my = ++RUN; takeOver(p); p.ready = false; p.playing = true; hint.hidden = true; inp.classList.remove("ready"); inp.innerHTML = '<span class="cur"></span>';
    cur = i; rail(); upTo(i); const t = TURNS[i];
    notes.innerHTML = `<p class="turn">Turn ${i + 1} · ${esc(t.lab)}</p>`; let said = 0;
    const onLine = (l) => { const id = NOTE.get(l); if (id) { said++; notes.insertAdjacentHTML("beforeend", forkNote(id)); } };
    if (REDUCE) { scr.insertAdjacentHTML("beforeend", turnHtml(t)); follow(scr); t.frg.forEach(onLine); }
    else if (!(await playSplit(win, scr, inp, t, my, onLine, typed))) return;
    if (!said) notes.insertAdjacentHTML("beforeend", '<p class="quiet">Forge said nothing.</p>');
    notes.insertAdjacentHTML("beforeend", forkWo(t));
    offer(i + 1, 1600, my);
  };
  p.send = () => { if (p.ready) playTurn(next, true); };
  p.reset = () => { p.playing = false; cur = -1; rail(); upTo(0); notes.innerHTML = '<p class="turn">Notes on what Forge does appear here, as it happens.</p>'; offer(0, 0, ++RUN); };
  steps.onclick = (e) => { const b = e.target.closest("[data-i]"); if (b) playTurn(+b.dataset.i, false); };
  hint.onclick = () => p.send(); inp.onclick = () => p.send();
  register(p);
  rail(); upTo(0); notes.innerHTML = '<p class="turn">Notes on what Forge does appear here, as it happens.</p>';
  offer(0, 700, RUN);
}

/* ---------- a rule's or capability's card: its own short session ---------- */
const WO = { "typescript/vitest/untested-change": "No test, and no word on why there is none." };
export function mountSession(root, id) {
  const it = ITEMS.find((x) => x.id === id); if (!it) { root.remove(); return; }
  const t = turnFor(it), card = root.closest("[data-forge-page]");
  root.innerHTML = `${termHtml(t.cwd + " — claude")}<div class="now"></div>`;
  const win = root.querySelector(".win"), scr = root.querySelector(".scr"), inp = root.querySelector(".inp"), hint = root.querySelector(".hint"), now = root.querySelector(".now");
  const p = { root, ready: false, playing: false, visible: 0 };
  p.showHint = (on) => { hint.hidden = !(on && p.ready); };
  const unhit = () => card?.querySelectorAll(".forge-hit").forEach((x) => x.classList.remove("forge-hit"));
  const idle = () => {
    p.ready = true; p.playing = false; unhit();
    scr.innerHTML = `<div>${WEL(t.cwd)}</div>`; inp.innerHTML = esc(t.prompt) + '<span class="cur"></span>'; inp.classList.add("ready");
    hint.innerHTML = KEY(); p.showHint(ACTIVE === p);
    now.innerHTML = `<p class="wait">Plain Claude Code on the left, Forge on the right, from where they part. Send the prompt to see it act.</p>`;
  };
  const said = () => {
    const n = N[it.id];
    now.innerHTML = `<div class="h" data-e="${n.e}"><i></i>${esc(n.h)}</div><p>${esc(n.p)}</p>`;
    card?.querySelectorAll(`.forge-strip [data-step="${it.at}"]`).forEach((s) => s.classList.add("forge-hit"));
  };
  const without = () => { const v = t.cap && t.cap.nat; const s = WO[it.id] || (v && (typeof v === "string" ? v : v.slips)); if (s) now.insertAdjacentHTML("beforeend", `<p class="wo"><b>Without Forge:</b> ${esc(s)}</p>`); };
  const run = async () => {
    const my = ++RUN; takeOver(p); p.ready = false; p.playing = true; hint.hidden = true; inp.classList.remove("ready"); now.innerHTML = "";
    const permOf = new Map(); t.frg.forEach((l, j) => { const nx = t.frg[j + 1]; if (nx && nx.perm) permOf.set(l, idOf(nx)); });
    const onLine = (l) => { if ((idOf(l) || permOf.get(l)) === it.id) said(); };
    if (REDUCE) { scr.insertAdjacentHTML("beforeend", turnHtml(t)); follow(scr); said(); }
    else if (!(await playSplit(win, scr, inp, t, my, onLine, true))) return;
    without(); p.playing = false;
    await sleep(REDUCE ? 0 : 1200); if (my !== RUN) return;
    p.ready = true; p.again = true; hint.innerHTML = TOUCH ? "Tap to replay" : "Press <kbd>Enter ↵</kbd> to replay"; p.showHint(ACTIVE === p);
  };
  p.send = () => { if (!p.ready) return; if (p.again) { p.again = false; idle(); } run(); };
  p.reset = () => { p.again = false; idle(); };
  hint.onclick = () => p.send(); inp.onclick = () => p.send();
  register(p); idle();
}
