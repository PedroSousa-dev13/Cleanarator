import { useAppStore } from '../../app/store'

export function SystemScreen() {
  const currentView = useAppStore((state) => state.currentView)

  if (currentView !== 'system') return null

  return (
    <section className="screen" id="sis" aria-labelledby="h-sis">
      <h2 id="h-sis">Limpeza do Sistema</h2>
      <p className="lede">Temporários e caches, à la BleachBit — vês tudo antes de apagar (FR-05 a FR-07).</p>

      <div className="actions" style={{ marginBottom: '16px' }}>
        <button className="btn primary" disabled>Analisar categorias</button>
      </div>

      <div className="panel" id="sis-cats">
        <div className="cat">
          <div>
            <strong>Temp do utilizador</strong>
            <span className="pill gray">%TEMP%</span>
          </div>
          <div>0 ficheiros · <strong>0 MB</strong> <input type="checkbox" disabled style={{ marginLeft: '8px' }} /></div>
        </div>
        <div className="cat">
          <div><strong>Temp do sistema</strong></div>
          <div>0 ficheiros · <strong>0 MB</strong></div>
        </div>
        <div className="cat">
          <div><strong>Windows Update</strong></div>
          <div>0 ficheiros · <strong>0 MB</strong></div>
        </div>
        <div className="cat">
          <div>
            <strong>Cache do navegador</strong>
            <span className="pill blue">Edge</span>
          </div>
          <div>0 itens · <strong>0 MB</strong></div>
        </div>
        <div className="cat">
          <div><strong>Lixeira</strong></div>
          <div>0 itens · <strong>0 MB</strong></div>
        </div>
      </div>

      <div id="sis-empty" className="empty">
        <b>Sem nada recuperável</b>
        Nenhuma categoria tem itens removíveis.
      </div>

      <div className="actions">
        <button className="btn primary" disabled>Pré-visualizar e confirmar…</button>
      </div>
    </section>
  )
}