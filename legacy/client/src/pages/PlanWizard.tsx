import { useCallback, useEffect, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { api } from "../lib/api";
import { useI18n } from "../lib/i18n";
import type { PlanPayload } from "../lib/types";
import { PlanProvider, usePlan } from "../state/plan-context";
import { Button, Spinner } from "../components/ui";
import { TechStep } from "./steps/TechStep";
import { QuestionsStep } from "./steps/QuestionsStep";
import { RoadmapStep } from "./steps/RoadmapStep";
import { PrdStep } from "./steps/PrdStep";

export function PlanWizard() {
  const { planId = "" } = useParams();
  const navigate = useNavigate();
  const { t } = useI18n();
  const [payload, setPayload] = useState<PlanPayload | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      const data = await api.getPlan(planId);
      setPayload(data);
    } catch (err) {
      setError(err instanceof Error ? err.message : t.wizard.notFoundTitle);
    }
  }, [planId, t.wizard.notFoundTitle]);

  useEffect(() => {
    load();
  }, [load]);

  if (error) {
    return (
      <div className="flex h-dvh items-center justify-center px-4">
        <div className="space-y-3 text-center">
          <p className="text-lg font-semibold text-foreground">{t.wizard.notFoundTitle}</p>
          <p className="text-sm text-muted-foreground">{error}</p>
          <Button type="button" onClick={() => navigate("/")}>
            {t.wizard.notFoundAction}
          </Button>
        </div>
      </div>
    );
  }

  if (!payload) {
    return (
      <div className="flex h-dvh items-center justify-center">
        <div className="flex flex-col items-center gap-3">
          <Spinner className="size-7 text-primary" />
          <p className="text-sm text-muted-foreground">{t.wizard.loading}</p>
        </div>
      </div>
    );
  }

  return (
    <PlanProvider planId={planId} initial={payload}>
      <WizardStage planId={planId} />
    </PlanProvider>
  );
}

function WizardStage({ planId }: { planId: string }) {
  const { step, maxReachedStep } = usePlan();
  const effective = Math.min(Math.max(2, step), Math.max(2, maxReachedStep));

  return <div key={planId}>{renderStep(effective, planId)}</div>;
}

function renderStep(step: number, planId: string) {
  switch (step) {
    case 2:
      return <QuestionsStep />;
    case 3:
      return <TechStep />;
    case 4:
      return <RoadmapStep />;
    case 5:
      return <PrdStep planId={planId} />;
    default:
      return <QuestionsStep />;
  }
}
