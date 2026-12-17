import { Sidebar } from './app/Sidebar'
import { DashboardScreen } from './features/dashboard/DashboardScreen'
import { ProgramsScreen } from './features/programs/ProgramsScreen'
import { SystemScreen } from './features/system-clean/SystemScreen'
import { DeveloperScreen } from './features/developer-clean/DeveloperScreen'
import { ReportScreen } from './features/report/ReportScreen'

export function App() {
  return (
    <div className="app">
      <Sidebar />
      <main>
        <DashboardScreen />
        <ProgramsScreen />
        <SystemScreen />
        <DeveloperScreen />
        <ReportScreen />
      </main>
    </div>
  )
}

export default App