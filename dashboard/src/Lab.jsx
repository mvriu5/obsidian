import React, { useState } from 'react';
import { ArrowUpRight, Box, FlaskConical, Gauge, LoaderCircle, Play, ShieldCheck, Square, Users, Video } from 'lucide-react';
import './Lab.css';

const labUrl = 'http://127.0.0.1:8765';
const statusLabels = {
  idle: 'Aus', starting: 'Startet …', running: 'Bereit', stopping: 'Wird beendet …', failed: 'Beendet'
};
const tools = [
  [Users, 'Testspieler', 'Erstelle einzelne Gegner, wähle ihr Verhalten und simuliere unterschiedliche Ping-Werte.'],
  [Gauge, 'Härtetest', 'Prüfe die Warteschlange und den Rundenwechsel in einer begrenzten Testserie.'],
  [Video, 'Analyse', 'Verfolge einzelne Duelle in 3D und spiele aufgezeichnete Bewegungen erneut ab.']
];

function Preview() {
  return <section className="lab29-preview">
    <div className="lab29-field" aria-hidden="true">
      <img src="/maps/8.png" alt="" />
      <span><Box size={14} /> Sakura</span>
    </div>
    <div className="lab29-intro">
      <span className="lab29-kicker"><ShieldCheck size={16}/> Isolierte Testumgebung</span>
      <h2>Practice unter Last testen</h2>
      <p>Das Lab startet eine leere lokale Serverinstanz mit eigenen Welten und Statistiken. Du entscheidest danach, wann Spieler beitreten und Testserien beginnen.</p>
      <dl>
        <div><dt>Minecraft</dt><dd>127.0.0.1:25566</dd></div>
        <div><dt>Kapazität</dt><dd>40 Plätze</dd></div>
      </dl>
    </div>
  </section>;
}

export default function Lab({ data, act }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [confirm, setConfirm] = useState(false);
  const phase = data.labStatus || (data.labRunning ? 'running' : 'idle');
  const live = phase === 'running';
  const working = busy || phase === 'starting' || phase === 'stopping';

  async function send(action) {
    setError('');
    setBusy(true);
    setConfirm(false);
    try {
      await act(action);
    } catch (e) {
      setError(e.message || 'Die Aktion ist fehlgeschlagen.');
    } finally {
      setBusy(false);
    }
  }

  return <div className="lab29">
    <div className="lab29-toolbar">
      <div className="lab29-title">
        <FlaskConical size={18}/><strong>Sandbox</strong>
        <span className={'lab29-state lab29-'+phase} role="status">{statusLabels[phase]}</span>
        {live && <code>127.0.0.1:25566</code>}
      </div>
      {live && <a className="btn" href={labUrl+'/tools'} target="_blank" rel="noopener noreferrer">Separat öffnen <ArrowUpRight size={15}/></a>}
      {data.standaloneLab ? <small>Beenden mit Strg+C im Lab-Fenster</small> : live ? <button className="btn danger" disabled={busy || confirm} onClick={()=>setConfirm(true)}><Square size={14}/> Lab stoppen</button>
        : <button className="btn primary" disabled={working} onClick={()=>send('labStart')}>
          {working ? <LoaderCircle className="lab29-spin" size={16}/> : <Play size={16}/>}
          {working ? 'Bitte warten' : 'Lab starten'}
        </button>}
    </div>
    {confirm && live && <div className="lab29-confirm" role="alert">
      <span>Laufende Tests beenden und alle Testspieler trennen?</span>
      <button className="btn" onClick={()=>setConfirm(false)}>Abbrechen</button>
      <button className="btn danger" onClick={()=>send('labStop')}>Tests beenden</button>
    </div>}
    {(error || phase==='failed') && <div className="lab29-error" role="alert">{error || 'Das Lab wurde unerwartet beendet. Prüfe Node.js 22+, die Serverkonsole und die Ports 8765 und 25566.'}</div>}
    {live ? <iframe className="lab29-frame" src={labUrl+'/embedded'} title="Practice Lab für lokale Testspieler" allow="fullscreen; clipboard-write" referrerPolicy="no-referrer" />
      : <>
        <Preview/>
        <div className="lab29-tools">{tools.map(([Icon, name, desc])=>
          <article key={name}><Icon size={20}/><h3>{name}</h3><p>{desc}</p></article>
        )}</div>
        <small>Benötigt Node.js 22 oder neuer. Der lokale Online-Test nutzt denselben Minecraft-Port.</small>
      </>}
  </div>;
}
