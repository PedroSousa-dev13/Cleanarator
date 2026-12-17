import { useAppStore } from '../../app/store'

export function DashboardScreen() {
  const currentView = useAppStore((state) => state.currentView)

  if (currentView !== 'dashboard') return null

  return (
    <section className="screen active" id="dash" aria-labelledby="h-dash">
      <h2 id="h-dash">Dashboard</h2>
      <p className="lede">Espaço recuperável por categoria. As análises são voluntárias e nada é apagado sem confirmação.</p>
      <div className="cards">
        <div className="card">
          <div className="k">Temporários e caches</div>
          <div className="v">0 GB</div>
          <div className="d">0 ficheiros · 0 categorias</div>
          <div className="bar"><i style={{ width: '0%' }} /></div>
        </div>
        <div className="card">
          <div className="k">Resíduos de desinstalação</div>
          <div className="v">0 MB</div>
          <div className="d">0 programas com resíduos</div>
          <div className="bar"><i style={{ width: '0%' }} /></div>
        </div>
        <div className="card">
          <div className="k">Caches de build</div>
          <div className="v">0 GB</div>
          <div className="d">0 pastas analisadas</div>
          <div className="bar"><i style={{ width: '0%' }} /></div>
        </div>
      </div>
      <div className="actions">
        <button className="btn primary">Analisar agora</button>
        <button className="btn">Ver programas instalados</button>
        <button className="btn ghost">Ver último relatório</button>
      </div>
      <div className="panel" style={{ marginTop: '18px' }}>
        <div className="row">
          <strong>Estado vazio</strong>
          <span className="pill gray">{new Date().toISOString().split('T')[0]}</span>
        </div>
        <p className="lede" style={{ marginTop: '8px 0 0' }}>Sem análises recentes — as cat. mostram 0 até que se analise.</p>
      </div>
    </section>
  )
}