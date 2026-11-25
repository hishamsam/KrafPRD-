import { Navigate, Route, Routes } from "react-router-dom";
import { ByomDrawer } from "./components/ByomDrawer";
import { PlanCreate } from "./pages/PlanCreate";
import { PlanWizard } from "./pages/PlanWizard";
import { TasksWorkspace } from "./pages/TasksWorkspace";

export function App() {
  return (
    <>
      <Routes>
        <Route path="/" element={<PlanCreate />} />
        <Route path="/plans/:planId" element={<PlanWizard />} />
        <Route path="/plans/:planId/tasks" element={<TasksWorkspace />} />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
      <ByomDrawer />
    </>
  );
}
