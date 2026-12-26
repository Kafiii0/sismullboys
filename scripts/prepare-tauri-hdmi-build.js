const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

console.log('[Build] Building Next.js static export for BIFROST HDMI Shield v2.0...');
execSync('npm run build', { stdio: 'inherit' });

const outDir = path.join(__dirname, '..', 'out');
const outHdmiDir = path.join(__dirname, '..', 'out-hdmi');

// Build a razor-thin frontend bundle containing ONLY hdmi-desktop + _next assets
if (fs.existsSync(outHdmiDir)) {
  fs.rmSync(outHdmiDir, { recursive: true, force: true });
}
fs.mkdirSync(outHdmiDir, { recursive: true });

const hdmiHtml = path.join(outDir, 'hdmi-desktop.html');
if (!fs.existsSync(hdmiHtml)) {
  throw new Error('Missing out/hdmi-desktop.html after Next.js build');
}
fs.copyFileSync(hdmiHtml, path.join(outHdmiDir, 'index.html'));

const nextAssets = path.join(outDir, '_next');
if (fs.existsSync(nextAssets)) {
  fs.cpSync(nextAssets, path.join(outHdmiDir, '_next'), { recursive: true });
}

const brandLogo = path.join(outDir, 'bifrost_logo_brand.png');
if (fs.existsSync(brandLogo)) {
  fs.copyFileSync(brandLogo, path.join(outHdmiDir, 'bifrost_logo_brand.png'));
}

console.log('[Build] Ultra-lean frontend prepared in out-hdmi/ (zero website media bloat).');
