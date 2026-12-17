import { useAppStore } from '../../app/store'

export function DeveloperScreen() {
  const currentView = useAppStore((state) => state.currentView)

  if (currentView !== 'developer') return null

  return (
    <section className="screen" id="dev" aria-labelledby="h-dev">
      <h2 id="h-dev">Limpeza Developer</h2>
      <p className="lede">Caches de build nas pastas que escolheste — a app nunca varre o disco inteiro por defeito (FR-08 a FR-10).</p>
      <div className="panel">
        <div className="folders">
          <span className="folder">Nenhuma pasta ainda...</span>
          <button className="btn ghost" style={{ padding: '2px 8px' }}>escolher pasta…</button>
        </div>
        <table>
          <thead>
            <tr>
              <th scope="col">Artefacto</th>
              <th scope="col">Tipo</th>
              <th scope="col">Caminho</th>
              <th scope="col">Espaço</th>
              <th scope="col"><span className="visually-hidden">Seleção</span></th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td colSpan={5} style={{ textAlign: 'center', color: '#9aa3b2' }}>
                Seleciona pastas para detetar caches
              </td>
            </tr>
          </tbody>
        </table>
        <div className="actions">
          <button className="btn" disabled>Medir espaço…</button>
          <button className="btn primary" disabled>Limpar selecionados…</button>
        </div>
      </div>
    </section>
  )
}