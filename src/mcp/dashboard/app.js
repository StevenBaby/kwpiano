const API_BASE = (() => {
  try {
    const q = new URLSearchParams(location.search).get('base');
    if (q) return q.replace(/\/+$/, '');
  } catch {}
  // When opened directly from disk or via VS Code Live Preview/Simple Browser,
  // the page is not served by kwpiano: connect to the default local MCP server.
  const servedByMcp =
    (location.protocol === 'http:' || location.protocol === 'https:') &&
    (location.pathname === '/' || location.pathname === '/index.html');
  return servedByMcp ? '' : 'http://127.0.0.1:47650';
})();
const $ = s => document.querySelector(s);
const fmt = n => (typeof n === 'number' && isFinite(n)) ? (Math.round(n * 100) / 100).toLocaleString() : String(n ?? '—');
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const rect = r => r ? `${fmt(r.x)},${fmt(r.y)} ${fmt(r.w)}×${fmt(r.h)}` : '—';

const I18N = {
  zh: {
    pageTitle:'kwpiano MCP Dashboard',
    connecting:'连接中…', connectionFailed:'连接失败: ',
    autoRefresh:'自动刷新', refresh:'刷新', themeToggle:'切换亮色/暗色主题',
    controls:'控制台', secondaryWindows:'二级窗口', viewportCommands:'Viewport 命令', appGroup:'应用',
    settings:'设置', terminal:'终端', vstPlugins:'VST 插件', prelude:'Prelude', nocturne:'Nocturne',
    open:'打开', close:'关闭', runViewportCmd:'执行 viewport_cmd',
    restartApp:'重启应用', quitApp:'退出应用',
    noAuthNote:'MCP 无鉴权，仅用于本机/可信网络调试',
    uiMetrics:'UI 指标', statWindow:'窗口逻辑尺寸',
    windowState:'窗口状态', logs:'日志', mainLog:'主日志', mcpLog:'MCP 日志', lines:'行数',
    configPreview:'config.json 预览', refreshConfig:'刷新配置',
    sectionCol:'section', scalarCol:'scalar', valueCol:'value',
    noSections:'暂无 sections', noScalars:'暂无 scalars', notOpen:'未打开 / 不可用',
    updatedAt:'更新于 ', refreshed:'已刷新',
    logFetchFailed:'日志获取失败: ',
    opened:'已打开 ', closed:'已关闭 ',
    openFailed:'打开失败: ', closeFailed:'关闭失败: ',
    vpSent:'viewport_cmd 已发送', vpFailed:'viewport_cmd 失败: ',
    restartConfirm:'确定重启 kwpiano？（当前窗口会关闭，新进程会自动启动）',
    restarting:'重启中，新 PID ', restartFailed:'重启失败: ',
    quitConfirm:'确定退出 kwpiano？', quitSent:'已发送退出请求', quitFailed:'退出失败: ',
    noMetrics:'暂无指标', unknownError:'错误'
  },
  en: {
    pageTitle:'kwpiano MCP Dashboard',
    connecting:'Connecting…', connectionFailed:'Connection failed: ',
    autoRefresh:'Auto refresh', refresh:'Refresh', themeToggle:'Toggle light/dark theme',
    controls:'Controls', secondaryWindows:'Secondary windows', viewportCommands:'Viewport commands', appGroup:'App',
    settings:'Settings', terminal:'Terminal', vstPlugins:'VST Plugins', prelude:'Prelude', nocturne:'Nocturne',
    open:'Open', close:'Close', runViewportCmd:'Run viewport_cmd',
    restartApp:'Restart app', quitApp:'Quit app',
    noAuthNote:'MCP has no authentication — use only on trusted local networks',
    uiMetrics:'UI metrics', statWindow:'window logical',
    windowState:'Window state', logs:'Logs', mainLog:'Main log', mcpLog:'MCP log', lines:'Lines',
    configPreview:'config.json preview', refreshConfig:'Refresh config',
    sectionCol:'section', scalarCol:'scalar', valueCol:'value',
    noSections:'No sections', noScalars:'No scalars', notOpen:'Not open / unavailable',
    updatedAt:'Updated ', refreshed:'Refreshed',
    logFetchFailed:'Failed to fetch log: ',
    opened:'Opened ', closed:'Closed ',
    openFailed:'Open failed: ', closeFailed:'Close failed: ',
    vpSent:'viewport_cmd sent', vpFailed:'viewport_cmd failed: ',
    restartConfirm:'Restart kwpiano? The current window will close and a new process will start.',
    restarting:'Restarting, new PID ', restartFailed:'Restart failed: ',
    quitConfirm:'Quit kwpiano?', quitSent:'Quit request sent', quitFailed:'Quit failed: ',
    noMetrics:'No metrics', unknownError:'error'
  }
};
let lang = 'zh';
const T = key => (I18N[lang] && I18N[lang][key]) || I18N.en[key] || key;

const cache = {info:'', sections:'', scalars:'', viewports:'', log:'', config:'', stats:{}};
let logKind = 'main';
let busy = false;
let toastTimer = 0;
let lastMetrics = null;
let lastViewports = null;

const THEME_KEY = 'kwpiano_dashboard_theme';
const LANG_KEY = 'kwpiano_dashboard_lang';

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme;
  const sw = $('#themeSwitch');
  if (sw) sw.checked = theme === 'dark';
}
function onThemeSwitch() {
  const sw = $('#themeSwitch');
  const next = sw && sw.checked ? 'dark' : 'light';
  applyTheme(next);
  try { localStorage.setItem(THEME_KEY, next); } catch {}
}
function initTheme() {
  let saved = null;
  try { saved = localStorage.getItem(THEME_KEY); } catch {}
  if (saved === 'light' || saved === 'dark') { applyTheme(saved); return; }
  const prefersLight = window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches;
  applyTheme(prefersLight ? 'light' : 'dark');
}

function applyStaticLang() {
  document.documentElement.lang = lang === 'zh' ? 'zh-CN' : 'en';
  document.title = T('pageTitle');
  document.querySelectorAll('[data-i18n]').forEach(el => { el.textContent = T(el.dataset.i18n); });
  document.querySelectorAll('[data-i18n-title]').forEach(el => { el.title = T(el.dataset.i18nTitle); });
  const zh = $('#langZh'), en = $('#langEn');
  if (zh) zh.classList.toggle('active', lang === 'zh');
  if (en) en.classList.toggle('active', lang === 'en');
}
function applyLang() {
  applyStaticLang();
  cache.info = ''; cache.sections = ''; cache.scalars = ''; cache.viewports = '';
  cache.log = ''; cache.config = ''; cache.stats = {};
  initWinRows();
  if (lastMetrics) renderMetrics(lastMetrics);
  if (lastViewports) renderViewports(lastViewports);
  refreshLog(true);
  refreshConfig(true);
  refreshAll();
}
function setLang(next) {
  if (next === lang) return;
  lang = next;
  try { localStorage.setItem(LANG_KEY, next); } catch {}
  applyLang();
}
function initLang() {
  let saved = null;
  try { saved = localStorage.getItem(LANG_KEY); } catch {}
  if (saved === 'zh' || saved === 'en') { lang = saved; }
  else {
    const nav = (navigator.language || 'zh').toLowerCase();
    lang = nav.startsWith('zh') ? 'zh' : 'en';
  }
  applyStaticLang();
}

function winDefs() {
  return [
    ['settings', T('settings')], ['log', T('terminal')], ['vst', T('vstPlugins')],
    ['prelude', T('prelude')], ['nocturne', T('nocturne')]
  ];
}
function initWinRows() {
  $('#winRows').innerHTML = winDefs().map(([key, label]) => `
    <div class="win-row">
      <span class="name">${esc(label)}</span>
      <button class="primary" onclick="openWin('${key}')">${esc(T('open'))}</button>
      <button class="ghost" onclick="closeWin('${key}')">${esc(T('close'))}</button>
    </div>`).join('');
}

function setText(id, text) {
  if (cache.stats[id] === text) return;
  cache.stats[id] = text;
  const el = document.getElementById(id);
  if (el) el.textContent = text;
}
function setHTML(id, key, html) {
  if (cache[key] === html) return;
  cache[key] = html;
  $(id).innerHTML = html;
}
function toast(msg, bad) {
  const el = $('#toast');
  el.textContent = msg;
  el.className = bad ? 'bad' : 'ok';
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.textContent = ''; }, 4000);
}
async function api(path) {
  const r = await fetch(API_BASE + path + (path.includes('?') ? '&' : '?') + 't=' + Date.now(), {cache: 'no-store'});
  if (!r.ok) throw new Error(r.status + ' ' + await r.text());
  return await r.json();
}
async function tool(name, args = {}) {
  const r = await fetch(API_BASE + '/mcp', {
    method: 'POST', headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({jsonrpc: '2.0', id: Date.now(), method: 'tools/call', params: {name, arguments: args}})
  });
  const j = await r.json();
  const txt = j?.result?.content?.[0]?.text ?? JSON.stringify(j);
  let obj;
  try { obj = JSON.parse(txt); } catch { obj = txt; }
  if (obj && typeof obj === 'object' && obj.error) throw new Error(obj.error);
  return obj;
}

function renderMetrics(m) {
  lastMetrics = m;
  if (!m || m.error) {
    setText('st-window', m?.error || T('noMetrics'));
    return;
  }
  setText('st-window', `${fmt(m.window_logical?.w)} × ${fmt(m.window_logical?.h)}`);
  setText('st-content_width', fmt(m.content_width));
  setText('st-ui_scale', fmt(m.ui_scale));
  setText('st-pixels_per_point', fmt(m.pixels_per_point));
  setText('st-scale_factor', fmt(m.scale_factor));
  setText('st-frame', fmt(m.frame));
  setText('st-logic_tick', fmt(m.logic_tick));
  setText('st-window_ui_ticks', (m.window_ui_ticks || []).map(x => `${x.name}:${x.ui_tick}`).join(' ') || '—');

  const secHtml = `<tr><th>${esc(T('sectionCol'))}</th><th>x</th><th>y</th><th>w</th><th>h</th></tr>` +
    ((m.sections || []).map(s => `<tr><td>${esc(s.name)}</td><td class="num">${fmt(s.x)}</td><td class="num">${fmt(s.y)}</td><td class="num">${fmt(s.w)}</td><td class="num">${fmt(s.h)}</td></tr>`).join('') || `<tr><td colspan="5" class="empty">${esc(T('noSections'))}</td></tr>`);
  setHTML('#sections', 'sections', secHtml);
  const scHtml = `<tr><th>${esc(T('scalarCol'))}</th><th>${esc(T('valueCol'))}</th></tr>` +
    (Object.entries(m.scalars || {}).map(([k, v]) => `<tr><td>${esc(k)}</td><td class="num">${fmt(v)}</td></tr>`).join('') || `<tr><td colspan="2" class="empty">${esc(T('noScalars'))}</td></tr>`);
  setHTML('#scalars', 'scalars', scHtml);
}

function renderViewports(vps) {
  lastViewports = vps;
  if (!vps || vps.error) {
    setHTML('#viewports', 'viewports', `<tr><td class="bad">${esc(vps?.error || T('unknownError'))}</td></tr>`);
    return;
  }
  let html = `<tr><th>window</th><th>inner rect</th><th>outer rect</th><th>state</th><th>title</th></tr>`;
  for (const [name, v] of Object.entries(vps)) {
    if (!v) {
      html += `<tr><td>${esc(name)}</td><td colspan="4" class="empty">${esc(T('notOpen'))}</td></tr>`;
      continue;
    }
    const state = [
      v.maximized ? 'max' : '', v.minimized ? 'min' : '', v.fullscreen ? 'fullscreen' : '',
      v.focused ? 'focused' : '', v.visible ? 'visible' : 'hidden', v.occluded ? 'occluded' : ''
    ].filter(Boolean).join(' ');
    html += `<tr><td>${esc(name)}</td><td class="mono">${esc(rect(v.inner_rect))}</td><td class="mono">${esc(rect(v.outer_rect))}</td><td>${esc(state || '—')}</td><td class="title" title="${esc(v.title || '')}">${esc(v.title || '')}</td></tr>`;
  }
  setHTML('#viewports', 'viewports', html);
}

async function refreshLog(force = false) {
  if (!force && document.hidden) return;
  const n = Math.max(1, Math.min(2000, parseInt($('#logLines').value || '120', 10)));
  try {
    const path = logKind === 'mcp' ? `/api/mcp-log?lines=${n}` : `/api/log?lines=${n}`;
    const j = await api(path);
    const text = (j.lines || []).join('\n');
    if (text === cache.log) return;
    cache.log = text;
    const el = $('#log');
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
    el.textContent = text;
    if (atBottom || force) el.scrollTop = el.scrollHeight;
  } catch (e) { toast(T('logFetchFailed') + e.message, true); }
}
function showLog(kind) {
  logKind = kind;
  $('#tab-main').classList.toggle('active', kind === 'main');
  $('#tab-mcp').classList.toggle('active', kind === 'mcp');
  cache.log = '';
  refreshLog(true);
}

async function refreshConfig(force = false) {
  if (!force && !$('#configDetails').open) return;
  try {
    const c = await api('/api/config');
    const text = JSON.stringify(c, null, 2);
    if (text !== cache.config) {
      cache.config = text;
      $('#config').textContent = text;
    }
  } catch (e) { $('#config').textContent = T('unknownError') + ': ' + e.message; }
}

async function refreshAll(manual = false) {
  if (busy) return;
  busy = true;
  try {
    const [info, m, vp] = await Promise.all([api('/api/info'), api('/api/metrics'), api('/api/viewports')]);
    const infoTxt = `${info.name} v${info.version} · pid ${info.pid} · ${info.mcp_host}:${info.mcp_port}`;
    if (infoTxt !== cache.info) {
      cache.info = infoTxt;
      $('#info').textContent = infoTxt;
    }
    renderMetrics(m);
    renderViewports(vp);
    if (manual) {
      $('#metricTime').textContent = T('updatedAt') + new Date().toLocaleTimeString();
      toast(T('refreshed'));
    }
    await refreshLog(manual);
  } catch (e) {
    $('#info').textContent = T('connectionFailed') + e.message;
  } finally {
    busy = false;
  }
}

async function openWin(w) {
  try { await tool('ui_open', {window: w}); toast(T('opened') + w); setTimeout(() => refreshAll(), 300); }
  catch (e) { toast(T('openFailed') + e.message, true); }
}
async function closeWin(w) {
  try { await tool('ui_close', {window: w}); toast(T('closed') + w); setTimeout(() => refreshAll(), 300); }
  catch (e) { toast(T('closeFailed') + e.message, true); }
}
async function execViewport() {
  const window = $('#vpwin').value, cmd = $('#vpcmd').value;
  try {
    const r = await tool('viewport_cmd', {window, cmd});
    $('#viewportMsg').textContent = `${window} ${cmd}: ${JSON.stringify(r)}`;
    toast(T('vpSent'));
    setTimeout(() => refreshAll(), 300);
  } catch (e) { toast(T('vpFailed') + e.message, true); }
}
async function restartApp() {
  if (!confirm(T('restartConfirm'))) return;
  try { const r = await tool('app_restart', {}); toast(T('restarting') + r.new_pid); }
  catch (e) { toast(T('restartFailed') + e.message, true); }
}
async function quitApp() {
  if (!confirm(T('quitConfirm'))) return;
  try { await tool('app_quit', {}); toast(T('quitSent')); }
  catch (e) { toast(T('quitFailed') + e.message, true); }
}

initTheme();
initLang();
initWinRows();
$('#configDetails').addEventListener('toggle', () => { if ($('#configDetails').open) refreshConfig(true); });
document.addEventListener('visibilitychange', () => { if (!document.hidden && $('#auto').checked) refreshAll(); });
refreshAll();
setInterval(() => { if ($('#auto').checked && !document.hidden) refreshAll(); }, 1500);
setInterval(() => { if ($('#auto').checked && !document.hidden) refreshConfig(); }, 4000);
