import { useAppStore, type View } from './app/store'

const icons: Record<string, string> = { dashboard: '◫', programs: '▦', system: '✳', developer: '⌘', report: '≡' }
const nav: { id: View; label: string; caption: string }[] = [
  { id: 'dashboard', label: 'Overview', caption: 'Your workspace' },
  { id: 'programs', label: 'Applications', caption: 'Manage installed apps' },
  { id: 'system', label: 'System cleanup', caption: 'Temporary files & cache' },
  { id: 'developer', label: 'Developer cleanup', caption: 'Build files & dependencies' },
  { id: 'report', label: 'Activity', caption: 'Your cleanup history' },
]

function App() {
  const view = useAppStore(s => s.currentView)
  const navigate = useAppStore(s => s.setCurrentView)
  const current = nav.find(item => item.id === view)!
  return <div className="app-shell">
    <aside className="sidebar">
      <div className="brand"><div className="brand-mark">✳</div><div><strong>cleanarator<span>.</span></strong><small>YOUR SPACE, SIMPLIFIED</small></div></div>
      <div className="nav-label">WORKSPACE</div>
      <nav aria-label="Main navigation">{nav.map(item => <button key={item.id} className={view === item.id ? 'nav-item active' : 'nav-item'} aria-current={view === item.id ? 'page' : undefined} onClick={() => navigate(item.id)}><span className="nav-icon">{icons[item.id]}</span>{item.label}{view === item.id && <span className="nav-dot" />}</button>)}</nav>
      <div className="sidebar-bottom"><div className="side-symbol">✧</div><strong>A little more room<br />to breathe.</strong><p>A calmer way to take care of your PC.</p><span>EARLY PREVIEW <b>↗</b></span></div>
      <div className="version"><span className="status-dot" /> Prototype <span>v0.1.0</span></div>
    </aside>
    <main className="main"><header className="topbar"><div><span className="breadcrumb">WORKSPACE</span><span className="slash">/</span><span>{current.label}</span></div><div className="top-status"><span className="status-dot" /> Early preview</div></header>
      <div className="content">{view === 'dashboard' ? <Overview navigate={navigate} /> : <Detail view={view} navigate={navigate} />}</div>
    </main>
  </div>
}

function Overview({ navigate }: { navigate: (view: View) => void }) {
  return <><div className="page-heading"><div><div className="eyebrow"><span /> YOUR WORKSPACE</div><h1>A little cleaner.<br /><em>A lot lighter.</em></h1><p>One thoughtful place to manage your apps and clear away the clutter.</p></div><div className="heading-tag">BUILT FOR A CLEANER PC <span>✳</span></div></div>
    <div className="notice"><span className="notice-icon">i</span><div><strong>Welcome to the preview</strong><p>Cleaning and uninstall features are still in development. No scan has been run and no files have been changed.</p></div><span className="notice-badge">IN DEVELOPMENT</span></div>
    <div className="section-title"><div><span className="eyebrow muted">START HERE</span><h2>Make space for what matters.</h2><p>Choose an area to explore. You’ll always be in control.</p></div><span className="section-number">01 / 03</span></div>
    <div className="feature-grid">
      <Feature icon="▦" number="01" title="Applications" text="A clearer view of your installed apps and their leftover files." action="Explore applications" onClick={() => navigate('programs')} tone="peach" />
      <Feature icon="✳" number="02" title="System cleanup" text="Find temporary files and caches that may be taking up space." action="Explore cleanup" onClick={() => navigate('system')} tone="green" />
      <Feature icon="⌘" number="03" title="Developer cleanup" text="Keep project folders lighter by finding generated build files." action="Explore developer tools" onClick={() => navigate('developer')} tone="purple" />
    </div>
    <div className="bottom-grid"><div className="activity-card"><div><span className="eyebrow muted">YOUR ACTIVITY</span><h3>A fresh start.</h3><p>Your cleanup history will live here once this feature is available.</p><button className="text-button" onClick={() => navigate('report')}>View activity <span>↗</span></button></div><div className="activity-art">↗</div></div><div className="promise-card"><span className="promise-icon">✧</span><div><strong>Clarity comes first.</strong><p>The goal: review what’s found and choose what to remove before anything is deleted.</p></div></div></div>
    <footer>MADE FOR MORE SPACE <span>✳</span> DESIGNED FOR PEACE OF MIND</footer></>
}
function Feature({ icon, number, title, text, action, onClick, tone }: { icon: string; number: string; title: string; text: string; action: string; onClick: () => void; tone: string }) {
  return <button className="feature-card" onClick={onClick}><div className="feature-top"><span className={'feature-icon ' + tone}>{icon}</span><span className="feature-number">{number}</span></div><h3>{title}</h3><p>{text}</p><div className="feature-link">{action}<span>↗</span></div></button>
}
const details: Record<Exclude<View, 'dashboard'>, { eyebrow: string; title: string; description: string; icon: string; empty: string; body: string; items: string[] }> = {
  programs: { eyebrow: 'APP MANAGEMENT', title: 'Applications', description: 'Make room for the apps you actually use.', icon: '▦', empty: 'Your applications will appear here.', body: 'App discovery, uninstalling, and leftover detection are still being built.', items: ['Browse installed applications', 'Launch an application’s uninstaller', 'Review leftover files'] },
  system: { eyebrow: 'A FRESHER SYSTEM', title: 'System cleanup', description: 'A considered approach to clearing everyday clutter.', icon: '✳', empty: 'Nothing has been scanned yet.', body: 'System scanning and cleanup are still being built. Results will appear here when available.', items: ['Temporary files', 'Browser caches', 'Other supported cleanup categories'] },
  developer: { eyebrow: 'FOR YOUR PROJECTS', title: 'Developer cleanup', description: 'Keep the work. Clear the things you can rebuild.', icon: '⌘', empty: 'No project folders added.', body: 'Folder selection and build-file scanning are still being built.', items: ['Choose project folders', 'Find generated files', 'Review before removing'] },
  report: { eyebrow: 'THE BIG PICTURE', title: 'Activity', description: 'A record of the space you’ve made along the way.', icon: '≡', empty: 'Your story starts here.', body: 'Cleanup history and report export are still being built.', items: ['Review past cleanups', 'See items and space removed', 'Export a report'] },
}
function Detail({ view, navigate }: { view: Exclude<View, 'dashboard'>; navigate: (view: View) => void }) {
  const d = details[view]
  return <><button className="back" onClick={() => navigate('dashboard')}>← <span>Back to overview</span></button><div className="detail-heading"><div><div className="eyebrow"><span /> {d.eyebrow}</div><h1>{d.title}<em>.</em></h1><p>{d.description}</p></div><span className="detail-illustration">{d.icon}</span></div><div className="detail-layout"><div className="empty-card"><div className="empty-icon">{d.icon}</div><span className="eyebrow muted">COMING SOON</span><h2>{d.empty}</h2><p>{d.body}</p><span className="disabled-action" aria-disabled="true">Available in a future update <span>↗</span></span></div><div className="planned-card"><span className="eyebrow muted">THE PLAN</span><h3>What’s on the way</h3><p>Designed to give you a clear view and a choice at every step.</p><div className="planned-list">{d.items.map((item, i) => <div key={item}><span>0{i + 1}</span>{item}<b>↗</b></div>)}</div><div className="planned-note">✧ <span>These features are not available in this preview.</span></div></div></div></>
}
export default App
