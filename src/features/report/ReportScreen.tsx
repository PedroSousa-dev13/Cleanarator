import { useAppStore } from '../../app/store'

export function ReportScreen() {
  const currentView = useAppStore((state) => state.currentView)

  if (currentView !== 'report') return null

  return (
    <section className="screen" id="rel" aria-labelledby="h-rel">
      <h2 id="h-rel">Relatório</h2>
      <p className="lede">Ainda não há operações de limpeza para relatar.</p>
      <div className="cards">
        <div className="card">
          <div className="k">Espaço recuperado</div>
          <div className="v ok">0 MB</div>
          <div className="d">0 itens apagados</div>
          <div className="bar ok"><i style={{ width: '0%' }} /></div>
        </div>
        <div className="card">
          <div className="k">Não apagáveis</div>
          <div className="v">0</div>
          <div className="d">itens não apagáveis</div>
        </div>
        <div className="card">
          <div className="k">Caminhos protegidos</div>
          <div className="v ok">0</div>
          <div className="d">nenhum tocado — blocklist verificada no Rust</div>
        </div>
      </div>
      <div className="panel">
        <table>
          <thead>
            <tr>
              <th scope="col">Categoria</th>
              <th scope="col">Itens</th>
              <th scope="col">Espaço</th>
              <th scope="col">Resultado</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td colSpan={4} style={{ textAlign: 'center', color: '#9aa3b2' }}>
                Relatório aparecerá após operações de limpeza
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div className="actions">
        <button className="btn" disabled>Exportar relatório…</button>
      </div>
    </section>
  )
}