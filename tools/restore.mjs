// Verify the entire snapshot before reserving a new destination. The server
// and plugins must be installed separately, using the same Obsidian version.
import { createHash } from 'node:crypto';
import { createReadStream, createWriteStream } from 'node:fs';
import { lstat, mkdir, readFile, readdir, realpath } from 'node:fs/promises';
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import { pipeline } from 'node:stream/promises';

const help = `Obsidian-Backups
  node tools/restore.mjs --verify backups/obsidian-…
  node tools/restore.mjs backups/obsidian-… ../Obsidian-Restore

Der Zielordner muss neu sein. Sein übergeordneter Ordner muss existieren.
Benutze nur vertrauenswürdige Backups. SHA-256 erkennt beschädigte Daten,
aber keine absichtlichen Änderungen am Manifest.
Nach erfolgreicher Prüfung den Live-Server stoppen. Die passende Serverversion
und verwendete Plugins separat im Zielordner ergänzen. Konfiguration und
Zugriffsregeln prüfen und aus dem neuen Ordner starten.`;

function check(ok, message) {
  if (!ok) throw new Error(message);
}

function safeComponents(path) {
  check(typeof path === 'string' && path.length <= 2048 &&
    (['obsidian.toml', 'access.toml'].includes(path) || path.startsWith('worlds/')),
    'Ungültiger Dateipfad im Manifest');
  const parts = path.split('/');
  check(parts.length <= 65 && parts.every(p => p && p !== '.' && p !== '..' &&
    !/[<>:"\\|?*\x00-\x1f]|[ .]$/.test(p) &&
    !/^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(p)),
    'Unsicherer Dateipfad im Manifest');
  return parts;
}

async function hash(path) {
  const h = createHash('sha256');
  for await (const bytes of createReadStream(path)) h.update(bytes);
  return h.digest('hex');
}

async function validate(path, entry) {
  const info = await lstat(path);
  check(info.isFile() && info.size === entry.bytes && await hash(path) === entry.sha256,
    'Prüfung fehlgeschlagen für ' + entry.path);
}

async function inspect(root) {
  check((await lstat(root)).isDirectory(), 'Kein regulärer Backup-Ordner');
  const manifest = join(root, 'manifest.json');
  const info = await lstat(manifest);
  check(info.isFile() && info.size <= 32 * 1024 * 1024, 'Ungültige Manifestdatei');
  const m = JSON.parse(await readFile(manifest, 'utf8'));
  check(m?.format === 'obsidian-backup-v1' && Array.isArray(m.files) &&
    m.files.length > 0 && m.files.length <= 262144, 'Ungültiges Manifest');
  const byName = new Map(), unique = new Set();
  for (const entry of m.files) {
    safeComponents(entry?.path);
    check(Number.isSafeInteger(entry.bytes) && entry.bytes >= 0 &&
      typeof entry.sha256 === 'string' && /^[a-f0-9]{64}$/.test(entry.sha256),
      'Ungültige Prüfdaten für ' + entry.path);
    const key = entry.path.toLowerCase();
    check(!unique.has(key), 'Doppelter Pfad im Manifest');
    unique.add(key);
    byName.set(entry.path, entry);
  }
  check(m.files.some(e => e.path.startsWith('worlds/')), 'Keine Weltdaten');
  // Walk actual directory entries, rejecting links and unexpected files.
  async function walk(parts) {
    check(parts.length <= 64, 'Zu viele Unterordner');
    for (const name of await readdir(join(root, ...parts))) {
      const path = [...parts, name].join('/');
      if (path === 'manifest.json') continue;
      const src = join(root, ...parts, name);
      const stat = await lstat(src);
      if (stat.isDirectory()) {
        check(parts.length > 0 || name === 'worlds', 'Unerwarteter Ordner ' + name);
        await walk([...parts, name]);
      } else {
        const entry = byName.get(path);
        check(stat.isFile() && entry, 'Unerwartete Datei oder Verknüpfung ' + path);
        await validate(src, entry);
        byName.delete(path);
      }
    }
  }
  await walk([]);
  check(byName.size === 0, 'Unvollständiges Backup');
  return m.files;
}

async function main(args) {
  if (args.length === 1 && args[0] === '--help') return console.log(help);
  check(args.length === 2 && args.every(Boolean), help);
  const verify = args[0] === '--verify';
  const root = resolve(verify ? args[1] : args[0]);
  const files = await inspect(root);
  console.log('SHA-256 geprüft für ' + files.length + ' Dateien.');
  if (verify) return;
  const target = resolve(args[1]);
  const parent = await realpath(dirname(target));
  const dest = join(parent, basename(target));
  const rel = relative(await realpath(root), dest);
  check(rel === '..' || rel.startsWith('..' + sep) || isAbsolute(rel),
    'Das Ziel muss außerhalb des Backups liegen.');
  // No recursive mkdir here. Fail even for empty existing destinations.
  await mkdir(dest);
  try {
    const dirs = new Set();
    for (const entry of files) {
      const parts = safeComponents(entry.path);
      let dir = dest;
      for (const part of parts.slice(0, -1)) {
        dir = join(dir, part);
        if (!dirs.has(dir)) {
          await mkdir(dir);
          dirs.add(dir);
        }
        check((await lstat(dir)).isDirectory(), 'Unsicherer Zielordner');
      }
      const output = join(dest, ...parts);
      await pipeline(createReadStream(join(root, ...parts)),
        createWriteStream(output, { flags: 'wx', mode: 0o600 }));
      await validate(output, entry);
    }
  } catch (e) {
    throw new Error('Ziel unvollständig, nicht starten. ' + e.message);
  }
  console.log('Wiederhergestellt und geprüft in ' + dest);
  console.log('Server und Plugins separat ergänzen. Hinweise mit --help.');
}

main(process.argv.slice(2)).catch(e => {
  console.error(e.message);
  process.exitCode = 1;
});
