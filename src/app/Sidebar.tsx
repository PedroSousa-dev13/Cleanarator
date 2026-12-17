import { useAppStore } from './store'

const navItems = [
  { id: 'dashboard' as const, label: 'Dashboard' },
  { id: 'programs' as const, label: 'Programas Instalados' },
  { id: 'system' as const, label: 'Limpeza do Sistema' },
  { id: 'developer' as const, label: 'Limpeza Developer' },
  { id: 'report' as const, label: 'Relatório' }
]

export function Sidebar() {
  const currentView = useAppStore((state) => state.currentView)
  const setCurrentView = useAppStore((state) => state.setCurrentView)

  return (
    <aside>
      <h1>Clean<span>arator</span></h1>
      <div className="sub">limpeza profunda · desktop</div>
      <nav aria-label="Navegação principal">
        {navItems.map(item => (
          <button
            key={item.id}
            className={currentView === item.id ? 'active' : ''}
            aria-current={currentView === item.id ? 'page' : undefined}
            onClick={() => setCurrentView(item.id)}
          >
            {item.label}
          </button>
        ))}
      </nav>
      <p className="note">Nada é apagado sem confirmação explícita do que foi encontrado. (D-04, FR-11)</p>
    </aside>
  )
}