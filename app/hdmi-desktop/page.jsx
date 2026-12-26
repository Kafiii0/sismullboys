'use client';

import { useState, useEffect, useCallback } from 'react';
import {
  Shield,
  ShieldAlert,
  EyeOff,
  Lock,
  MessageSquare,
  Bookmark,
  BellOff,
  Monitor,
  AppWindow,
  RefreshCw,
  Cpu,
  Ghost,
  Tv,
  Landmark,
  Banknote,
  KeyRound,
  Plus,
  X,
  GraduationCap,
  MapPin,
  FileCheck2,
  Code2,
  BookOpen,
  Zap,
} from 'lucide-react';

async function tauriInvoke(cmd, args = {}) {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke(cmd, args);
}

const DEFAULT_CONFIG = {
  enabled: true,
  output_open: true,
  panic: false,
  stealth_window: true,
  mask_style: 'mosaic',
  selected_monitor: 0,
  guard_ocr: true,
  guard_zero_leak: true,
  guard_personal_address: true,
  guard_academic_data: true,
  guard_academic_portal: false,
  guard_whatsapp: true,
  guard_finance_vault: true,
  guard_financial_amounts: true,
  guard_bookmark: true,
  guard_toast: true,
  guard_anti_loop: false,
  shielded_apps: [],
  custom_keywords: [],
};

export default function HDMIDesktopPage() {
  const [config, setConfig] = useState(DEFAULT_CONFIG);
  const [monitors, setMonitors] = useState([
    { index: 0, label: 'Layar 1 (Utama)' },
  ]);
  const [activeMaskCount, setActiveMaskCount] = useState(0);
  const [ocrReady, setOcrReady] = useState(false);
  const [ocrScanMs, setOcrScanMs] = useState(0);
  const [fps, setFps] = useState(30);
  const [apps, setApps] = useState([]);
  const [activeTab, setActiveTab] = useState('sensors'); // 'sensors' | 'apps' | 'keywords'
  const [activePreset, setActivePreset] = useState('mengajar'); // 'mengajar' | 'ujian' | 'coding'
  const [keywordInput, setKeywordInput] = useState('');

  const syncStatus = useCallback(async () => {
    try {
      const st = await tauriInvoke('get_shield_status');
      if (st) {
        setConfig(st.config);
        setMonitors(st.monitors || []);
        setActiveMaskCount(st.active_mask_count || 0);
        setOcrReady(Boolean(st.ocr_ready));
        setOcrScanMs(st.ocr_scan_ms || 0);
        setFps(st.fps || 0);
      }
    } catch {}
  }, []);

  const refreshApps = useCallback(async () => {
    try {
      const list = await tauriInvoke('list_open_apps');
      if (Array.isArray(list)) setApps(list);
    } catch {}
  }, []);

  useEffect(() => {
    syncStatus();
    refreshApps();
    const id = setInterval(syncStatus, 1000);
    return () => clearInterval(id);
  }, [syncStatus, refreshApps]);

  useEffect(() => {
    if (activeTab === 'apps') refreshApps();
  }, [activeTab, refreshApps]);

  const pushConfig = async (nextConfig) => {
    setConfig(nextConfig);
    try {
      const st = await tauriInvoke('update_shield_config', { newConfig: nextConfig });
      if (st) {
        setConfig(st.config);
        setActiveMaskCount(st.active_mask_count || 0);
      }
    } catch {}
  };

  const toggleField = (key) => {
    pushConfig({ ...config, [key]: !config[key] });
  };

  const applyPreset = (preset) => {
    setActivePreset(preset);
    if (preset === 'mengajar') {
      pushConfig({
        ...config,
        enabled: true,
        guard_ocr: true,
        guard_personal_address: true,
        guard_academic_data: true,
        guard_academic_portal: false,
        guard_whatsapp: true,
        guard_finance_vault: true,
        guard_financial_amounts: true,
        guard_bookmark: true,
        guard_toast: true,
      });
    } else if (preset === 'ujian') {
      pushConfig({
        ...config,
        enabled: true,
        guard_ocr: true,
        guard_personal_address: true,
        guard_academic_data: true,
        guard_academic_portal: true,
        guard_whatsapp: true,
        guard_finance_vault: true,
        guard_financial_amounts: true,
        guard_bookmark: true,
        guard_toast: true,
      });
    } else if (preset === 'coding') {
      pushConfig({
        ...config,
        enabled: true,
        guard_ocr: true,
        guard_personal_address: true,
        guard_academic_data: false,
        guard_academic_portal: false,
        guard_whatsapp: true,
        guard_finance_vault: true,
        guard_financial_amounts: true,
        guard_bookmark: true,
        guard_toast: true,
      });
    }
  };

  const toggleShieldedApp = (processName) => {
    const exists = config.shielded_apps.includes(processName);
    const nextApps = exists
      ? config.shielded_apps.filter((p) => p !== processName)
      : [...config.shielded_apps, processName];
    pushConfig({ ...config, shielded_apps: nextApps });
    setApps((prev) =>
      prev.map((a) =>
        a.process_name === processName ? { ...a, is_shielded: !exists } : a
      )
    );
  };

  const addCustomKeyword = (e) => {
    e.preventDefault();
    const trimmed = keywordInput.trim();
    if (trimmed.length < 2) return;
    if (config.custom_keywords.some((k) => k.toLowerCase() === trimmed.toLowerCase())) {
      setKeywordInput('');
      return;
    }
    const next = [...config.custom_keywords, trimmed];
    pushConfig({ ...config, custom_keywords: next });
    setKeywordInput('');
  };

  const removeCustomKeyword = (kw) => {
    const next = config.custom_keywords.filter((k) => k !== kw);
    pushConfig({ ...config, custom_keywords: next });
  };

  const sensors = [
    {
      key: 'guard_zero_leak',
      title: 'Zero-Leak Anti-Bocor (Saat Scroll)',
      desc: 'Tahan frame aman ~0,1d sampai OCR selesai scan halaman baru',
      icon: Zap,
      color: 'text-yellow-400 bg-yellow-500/10',
    },
    {
      key: 'guard_personal_address',
      title: 'Alamat Rumah & Data Pribadi',
      desc: 'Jl./RT-RW/Kode Pos, TTL, Ibu Kandung, NIK, NPWP, No. HP',
      icon: MapPin,
      color: 'text-orange-400 bg-orange-500/10',
    },
    {
      key: 'guard_academic_data',
      title: 'Data Akademik (NIM, NIP, Nilai)',
      desc: 'Sensor otomatis NIM/NIP/NIDN, IPK/nilai & kunci jawaban',
      icon: GraduationCap,
      color: 'text-blue-400 bg-blue-500/10',
    },
    {
      key: 'guard_academic_portal',
      title: 'Blokir Portal Akademik & Soal Ujian',
      desc: 'Sensor penuh tab iGracias, SIAKAD, Rekap Nilai, Soal UAS/UTS',
      icon: FileCheck2,
      color: 'text-cyan-400 bg-cyan-500/10',
    },
    {
      key: 'guard_ocr',
      title: 'Kredensial, Email & .env Secrets',
      desc: 'Email, password, OTP, API key, DB URI, URL token, crypto',
      icon: Lock,
      color: 'text-rose-400 bg-rose-500/10',
    },
    {
      key: 'guard_whatsapp',
      title: 'Obrolan Privat (WA / Telegram)',
      desc: 'WhatsApp, Telegram, Discord, Slack otomatis disensor',
      icon: MessageSquare,
      color: 'text-emerald-400 bg-emerald-500/10',
    },
    {
      key: 'guard_finance_vault',
      title: 'Bank, Password Vault & Email Web',
      desc: 'KlikBCA, Livin, BRImo, Gmail Inbox, Outlook, Bitwarden',
      icon: Landmark,
      color: 'text-violet-400 bg-violet-500/10',
    },
    {
      key: 'guard_financial_amounts',
      title: 'Saldo, Gaji & Nominal Privat',
      desc: 'Sensor Rp / $ dekat kata Saldo, Gaji, Tunjangan, Honor',
      icon: Banknote,
      color: 'text-teal-400 bg-teal-500/10',
    },
    {
      key: 'guard_bookmark',
      title: 'Baris Bookmark Browser',
      desc: 'Chrome, Edge, Brave, Firefox (DPI-aware)',
      icon: Bookmark,
      color: 'text-sky-400 bg-sky-500/10',
    },
    {
      key: 'guard_toast',
      title: 'Notifikasi Pop-up Masuk',
      desc: 'Tutup banner chat masuk di pojok kanan bawah',
      icon: BellOff,
      color: 'text-amber-400 bg-amber-500/10',
    },
  ];

  return (
    <div className="flex flex-col h-screen w-screen bg-[#0B0F19] text-slate-100 antialiased select-none overflow-hidden font-sans">
      {/* Top Bar */}
      <header className="px-5 pt-4 pb-3 border-b border-white/[0.06] flex items-center justify-between shrink-0">
        <div className="flex items-center gap-2.5">
          <div className="w-9 h-9 rounded-xl bg-black border border-white/15 flex items-center justify-center shadow-lg shadow-rose-500/15 overflow-hidden shrink-0">
            <img
              src="/bifrost_logo_brand.png"
              alt="BIFROST Logo"
              className="w-full h-full object-cover"
            />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <span className="font-bold text-sm tracking-tight text-white">BIFROST</span>
              <span className="text-[10px] font-semibold px-1.5 py-0.5 rounded bg-rose-500/15 text-rose-300 border border-rose-500/25">
                SHIELD
              </span>
            </div>
            <p className="text-[11px] text-slate-400 leading-none mt-0.5">
              Real-Time Presentation Privacy
            </p>
          </div>
        </div>

        <button
          onClick={() => toggleField('stealth_window')}
          title="Sembunyikan panel kontrol ini agar tidak ikut tertangkap di Clean Output"
          className={`flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-[11px] font-semibold border transition-all ${
            config.stealth_window
              ? 'bg-indigo-500/15 text-indigo-300 border-indigo-500/30'
              : 'bg-white/[0.03] text-slate-400 border-white/10 hover:bg-white/[0.06]'
          }`}
        >
          <Ghost className="w-3.5 h-3.5" />
          <span>{config.stealth_window ? 'Stealth ON' : 'Stealth OFF'}</span>
        </button>
      </header>

      {/* Main Content */}
      <main className="flex-1 overflow-y-auto px-5 py-3.5 space-y-3">
        {/* Hero Master Switch Card */}
        <div
          className={`rounded-2xl p-3.5 border transition-all ${
            config.panic
              ? 'bg-red-950/50 border-red-500/40'
              : config.enabled
              ? 'bg-gradient-to-br from-slate-900 to-slate-900/60 border-emerald-500/25'
              : 'bg-slate-900/50 border-white/[0.07]'
          }`}
        >
          <div className="flex items-center justify-between gap-3">
            <div>
              <div className="flex items-center gap-2">
                <span
                  className={`w-2 h-2 rounded-full ${
                    config.panic
                      ? 'bg-red-500 animate-ping'
                      : config.enabled
                      ? 'bg-emerald-400 animate-pulse'
                      : 'bg-slate-500'
                  }`}
                />
                <span className="text-xs font-bold tracking-wide uppercase text-white">
                  {config.panic
                    ? 'Panic Blackout Aktif'
                    : config.enabled
                    ? 'Proteksi Layar Aktif'
                    : 'Proteksi Dijeda'}
                </span>
              </div>
              <p className="text-[11px] text-slate-400 mt-1 leading-relaxed">
                Layar Anda <strong className="text-emerald-400">100% jelas</strong>. Bagikan{' '}
                <strong className="text-slate-200">BIFROST Clean Output</strong> ke Proyektor / Meet.
              </p>
            </div>

            <button
              onClick={() => toggleField('enabled')}
              className={`shrink-0 w-14 h-8 rounded-full p-1 transition-colors ${
                config.enabled ? 'bg-emerald-500' : 'bg-slate-700'
              }`}
            >
              <div
                className={`w-6 h-6 rounded-full bg-white shadow transition-transform ${
                  config.enabled ? 'translate-x-6' : 'translate-x-0'
                }`}
              />
            </button>
          </div>

          <div className="grid grid-cols-3 gap-2 mt-3 pt-2.5 border-t border-white/[0.06] text-center">
            <div className="rounded-lg bg-white/[0.03] py-1.5 px-2">
              <div className="text-[10px] text-slate-400">Output FPS</div>
              <div className="text-sm font-bold text-white">{fps || 0}</div>
            </div>
            <div className="rounded-lg bg-white/[0.03] py-1.5 px-2">
              <div className="text-[10px] text-slate-400">Area Disensor</div>
              <div className="text-sm font-bold text-rose-400">{activeMaskCount}</div>
            </div>
            <div className="rounded-lg bg-white/[0.03] py-1.5 px-2">
              <div className="text-[10px] text-slate-400">Windows OCR</div>
              <div className="text-sm font-bold text-emerald-400">
                {ocrReady ? `${ocrScanMs || 1} ms` : 'Init...'}
              </div>
            </div>
          </div>
        </div>

        {/* 1-Click Presets */}
        <div className="grid grid-cols-3 gap-1.5">
          {[
            { id: 'mengajar', label: 'Presentasi', icon: BookOpen },
            { id: 'ujian', label: 'Akademik', icon: FileCheck2 },
            { id: 'coding', label: 'Demo Coding', icon: Code2 },
          ].map((p) => {
            const Icon = p.icon;
            const active = activePreset === p.id;
            return (
              <button
                key={p.id}
                onClick={() => applyPreset(p.id)}
                className={`py-2 px-2 rounded-xl text-[11px] font-semibold flex items-center justify-center gap-1.5 border transition-all ${
                  active
                    ? 'bg-blue-500/20 text-blue-200 border-blue-400/40 shadow-sm'
                    : 'bg-white/[0.03] text-slate-400 border-white/[0.07] hover:bg-white/[0.06]'
                }`}
              >
                <Icon className="w-3.5 h-3.5" />
                <span>{p.label}</span>
              </button>
            );
          })}
        </div>

        {/* Clean Output + Panic Blackout Buttons */}
        <div className="grid grid-cols-2 gap-2">
          <button
            onClick={() => toggleField('output_open')}
            className={`py-2 px-3 rounded-xl text-xs font-bold flex items-center justify-center gap-1.5 transition-all border ${
              config.output_open
                ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/35 hover:bg-emerald-500/25'
                : 'bg-white/[0.05] text-slate-200 border-white/15 hover:bg-white/[0.1]'
            }`}
          >
            <Tv className="w-3.5 h-3.5" />
            <span>{config.output_open ? 'Output Terbuka' : 'Buka Clean Output'}</span>
          </button>

          <button
            onClick={() => toggleField('panic')}
            className={`py-2 px-3 rounded-xl text-xs font-bold flex items-center justify-center gap-1.5 transition-all border ${
              config.panic
                ? 'bg-red-600 text-white border-red-400 shadow-lg shadow-red-600/30'
                : 'bg-rose-500/10 text-rose-300 border-rose-500/25 hover:bg-rose-500/20'
            }`}
            title="Shortcut Global: Ctrl+Shift+B"
          >
            <ShieldAlert className="w-3.5 h-3.5" />
            <span>{config.panic ? 'Matikan Blackout' : 'Blackout (Ctrl+Shift+B)'}</span>
          </button>
        </div>

        {/* 3 Clean Navigation Tabs */}
        <div className="grid grid-cols-3 p-1 rounded-xl bg-white/[0.04] border border-white/[0.06]">
          <button
            onClick={() => setActiveTab('sensors')}
            className={`py-1.5 rounded-lg text-[11px] font-semibold flex items-center justify-center gap-1 transition-all ${
              activeTab === 'sensors'
                ? 'bg-slate-800 text-white shadow'
                : 'text-slate-400 hover:text-slate-200'
            }`}
          >
            <Cpu className="w-3.5 h-3.5" />
            <span>Sensor</span>
          </button>
          <button
            onClick={() => setActiveTab('apps')}
            className={`py-1.5 rounded-lg text-[11px] font-semibold flex items-center justify-center gap-1 transition-all ${
              activeTab === 'apps'
                ? 'bg-slate-800 text-white shadow'
                : 'text-slate-400 hover:text-slate-200'
            }`}
          >
            <AppWindow className="w-3.5 h-3.5" />
            <span>App ({config.shielded_apps.length})</span>
          </button>
          <button
            onClick={() => setActiveTab('keywords')}
            className={`py-1.5 rounded-lg text-[11px] font-semibold flex items-center justify-center gap-1 transition-all ${
              activeTab === 'keywords'
                ? 'bg-slate-800 text-white shadow'
                : 'text-slate-400 hover:text-slate-200'
            }`}
          >
            <KeyRound className="w-3.5 h-3.5" />
            <span>Kata ({config.custom_keywords.length})</span>
          </button>
        </div>

        {activeTab === 'sensors' && (
          <div className="space-y-3">
            <div className="rounded-2xl bg-white/[0.03] border border-white/[0.06] divide-y divide-white/[0.05]">
              {sensors.map((s) => {
                const Icon = s.icon;
                const on = Boolean(config[s.key]);
                return (
                  <div
                    key={s.key}
                    className="flex items-center justify-between px-3.5 py-2.5 hover:bg-white/[0.02] transition-colors"
                  >
                    <div className="flex items-center gap-3 min-w-0">
                      <div
                        className={`w-7 h-7 rounded-lg flex items-center justify-center shrink-0 ${s.color}`}
                      >
                        <Icon className="w-3.5 h-3.5" />
                      </div>
                      <div className="min-w-0">
                        <div className="text-xs font-semibold text-slate-100 truncate">
                          {s.title}
                        </div>
                        <div className="text-[10px] text-slate-400 truncate">
                          {s.desc}
                        </div>
                      </div>
                    </div>

                    <button
                      onClick={() => toggleField(s.key)}
                      className={`shrink-0 w-10 h-5 rounded-full p-0.5 transition-colors ${
                        on ? 'bg-rose-500' : 'bg-slate-700'
                      }`}
                    >
                      <div
                        className={`w-4 h-4 rounded-full bg-white shadow transition-transform ${
                          on ? 'translate-x-5' : 'translate-x-0'
                        }`}
                      />
                    </button>
                  </div>
                );
              })}
            </div>

            {/* Mask Style & Monitor Picker */}
            <div className="rounded-2xl bg-white/[0.03] border border-white/[0.06] p-3.5 space-y-3">
              <div>
                <div className="text-[10px] font-bold uppercase tracking-wider text-slate-400 mb-2">
                  Gaya Sensor Output
                </div>
                <div className="grid grid-cols-3 gap-2">
                  {[
                    { id: 'mosaic', label: 'Mozaik' },
                    { id: 'frosted', label: 'Frosted' },
                    { id: 'solid', label: 'Hitam Solid' },
                  ].map((st) => (
                    <button
                      key={st.id}
                      onClick={() => pushConfig({ ...config, mask_style: st.id })}
                      className={`py-1.5 rounded-lg text-[11px] font-semibold border transition-all ${
                        config.mask_style === st.id
                          ? 'bg-rose-500/15 text-rose-300 border-rose-500/40'
                          : 'bg-white/[0.02] text-slate-400 border-white/10 hover:bg-white/[0.05]'
                      }`}
                    >
                      {st.label}
                    </button>
                  ))}
                </div>
              </div>

              <div>
                <div className="flex items-center gap-1.5 text-[10px] font-bold uppercase tracking-wider text-slate-400 mb-1.5">
                  <Monitor className="w-3 h-3" />
                  <span>Layar Sumber yang Dipindai</span>
                </div>
                <select
                  value={config.selected_monitor}
                  onChange={(e) =>
                    pushConfig({
                      ...config,
                      selected_monitor: parseInt(e.target.value, 10) || 0,
                    })
                  }
                  className="w-full rounded-lg bg-slate-900 border border-white/10 px-3 py-2 text-xs text-slate-200 focus:outline-none focus:border-rose-500/50"
                >
                  {monitors.map((m) => (
                    <option key={m.index} value={m.index}>
                      {m.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          </div>
        )}

        {activeTab === 'apps' && (
          <div className="rounded-2xl bg-white/[0.03] border border-white/[0.06] p-3.5 space-y-2.5">
            <div className="flex items-center justify-between">
              <div>
                <div className="text-xs font-bold text-white">Aplikasi Terbuka</div>
                <div className="text-[10px] text-slate-400">
                  Disensor di Proyektor / Meet — tetap jelas di layar Anda
                </div>
              </div>
              <button
                onClick={refreshApps}
                className="p-1.5 rounded-lg bg-white/[0.05] hover:bg-white/[0.1] text-slate-300"
                title="Refresh daftar aplikasi"
              >
                <RefreshCw className="w-3.5 h-3.5" />
              </button>
            </div>

            <div className="space-y-1.5 max-h-[260px] overflow-y-auto pr-1">
              {apps.length === 0 ? (
                <div className="text-center py-6 text-xs text-slate-500">
                  Tidak ada jendela aplikasi lain yang terdeteksi.
                </div>
              ) : (
                apps.map((app) => (
                  <button
                    key={app.process_name}
                    onClick={() => toggleShieldedApp(app.process_name)}
                    className={`w-full flex items-center justify-between px-3 py-2 rounded-xl border text-left transition-all ${
                      app.is_shielded
                        ? 'bg-rose-500/15 border-rose-500/40 text-white'
                        : 'bg-white/[0.02] border-white/[0.06] text-slate-300 hover:bg-white/[0.05]'
                    }`}
                  >
                    <div className="min-w-0 pr-2">
                      <div className="text-xs font-semibold truncate">{app.title}</div>
                      <div className="text-[10px] text-slate-400 truncate">
                        {app.process_name}
                      </div>
                    </div>
                    <span
                      className={`shrink-0 text-[10px] font-bold px-2 py-0.5 rounded-full flex items-center gap-1 ${
                        app.is_shielded
                          ? 'bg-rose-500 text-white'
                          : 'bg-slate-800 text-slate-400'
                      }`}
                    >
                      {app.is_shielded ? (
                        <>
                          <EyeOff className="w-3 h-3" /> Disensor
                        </>
                      ) : (
                        'Tampil'
                      )}
                    </span>
                  </button>
                ))
              )}
            </div>
          </div>
        )}

        {activeTab === 'keywords' && (
          <div className="rounded-2xl bg-white/[0.03] border border-white/[0.06] p-3.5 space-y-3">
            <div>
              <div className="text-xs font-bold text-white">Daftar Kata Rahasia</div>
              <div className="text-[10px] text-slate-400 mt-0.5">
                Tambahkan alamat rumah, nama klien, atau kata rahasia agar selalu disensor otomatis di seluruh layar.
              </div>
            </div>

            <form onSubmit={addCustomKeyword} className="flex gap-2">
              <input
                type="text"
                value={keywordInput}
                onChange={(e) => setKeywordInput(e.target.value)}
                placeholder="Contoh: Buah Batu, Kunci UAS, Nama..."
                className="flex-1 rounded-xl bg-slate-900 border border-white/10 px-3 py-2 text-xs text-white placeholder:text-slate-500 focus:outline-none focus:border-rose-500/60"
              />
              <button
                type="submit"
                className="px-3 py-2 rounded-xl bg-rose-600 hover:bg-rose-500 text-white text-xs font-bold flex items-center gap-1 shrink-0"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>Tambah</span>
              </button>
            </form>

            {config.custom_keywords.length === 0 ? (
              <div className="text-center py-6 text-xs text-slate-500 border border-dashed border-white/10 rounded-xl">
                Belum ada kata rahasia tambahan.
              </div>
            ) : (
              <div className="flex flex-wrap gap-1.5 max-h-[200px] overflow-y-auto">
                {config.custom_keywords.map((kw) => (
                  <span
                    key={kw}
                    className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-rose-500/15 border border-rose-500/30 text-xs text-rose-200 font-medium"
                  >
                    <span>{kw}</span>
                    <button
                      onClick={() => removeCustomKeyword(kw)}
                      className="text-rose-400 hover:text-white"
                    >
                      <X className="w-3 h-3" />
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>
        )}
      </main>

      {/* Footer */}
      <footer className="px-5 py-2.5 border-t border-white/[0.06] flex items-center justify-between text-[10px] text-slate-500 shrink-0">
        <span>BIFROST Native Engine • Zero-Leak</span>
        <span>v2.6</span>
      </footer>
    </div>
  );
}
