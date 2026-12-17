import { useAppStore } from '../../app/store'

export function ProgramsScreen() {
  const currentView = useAppStore((state) => state.currentView)

  if (currentView !== 'programs') return null

  return (
    <section className="screen" id="progs" aria-labelledby="h-progs">
      <h2 id="h-progs">Programas Instalados</h2>
      <p className="lede">Desinstalação com remoção de resíduos, ao estilo do Revo Uninstaller (FR-01 a FR-04).</p>
      <div className="row" style={{ marginBottom: '10px' }}>
        <input
          type="search"
          placeholder="Filtrar programas…"
          aria-label="Filtrar programas instalados"
          style={{
            background: 'var(--panel)',
            border: '1px solid var(--line)',
            borderRadius: '8px',
            padding: '8px 12px',
            color: 'var(--txt)',
            fontSize: '13px',
            minWidth: '220px'
          }}
        />
        <span className="pill gray">0 de 0 programas</span>
      </div>
      <div className="panel">
        <table>
          <thead>
            <tr>
              <th scope="col">Programa</th>
              <th scope="col">Editora</th>
              <th scope="col">Versão</th>
              <th scope="col">Instalado em</th>
              <th scope="col"><span className="visually-hidden">Ações</span></th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td colSpan={5} style={{ textAlign: 'center', color: '#9aa3b2' }}>
                Lista aparecerá após a análise do sistema
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div className="panel">
        <div className="row">
          <strong>Resíduos encontrados após desinstalação</strong>
          <span className="pill orange">selecção explícita obrigatória</span>
        </div>
        <table>
          <thead>
            <tr>
              <th scope="col">Tipo</th>
              <th scope="col">Local</th>
              <th scope="col">Tamanho</th>
              <th scope="col"><span className="visually-hidden">Seleção</span></th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td colSpan={4} style={{ textAlign: 'center', color: '#9aa3b2' }}>
                Resíduos aparecerão após desinstalações
              </td>
            </tr>
          </tbody>
        </table>
        <div className="actions">
          <button className="btn primary" disabled>Apagar selecionados…</button>
          <button className="btn ghost" disabled>Seleccionar tudo</button>
          <button className="btn ghost" disabled>Procurar resíduos nouto programa</button>
        </div>
      </div>
    </section>
  )
}