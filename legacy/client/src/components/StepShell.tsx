import type { ReactNode } from "react";
import { useI18n } from "../lib/i18n";
import { usePlan } from "../state/plan-context";
import { ArrowLeftIcon, ArrowRightIcon } from "./Icons";
import { JourneySteps, type JourneyStage } from "./JourneySteps";
import { TopBar } from "./TopBar";
import { Button } from "./ui";

export function StepShell({
  children,
  active,
  showBack = true,
  showNext = true,
  nextLabel,
  onNext,
  backDisabled,
  nextDisabled,
}: {
  children: ReactNode;
  active: JourneyStage;
  showBack?: boolean;
  showNext?: boolean;
  nextLabel?: ReactNode;
  onNext?: () => void;
  backDisabled?: boolean;
  nextDisabled?: boolean;
}) {
  const { step, maxReachedStep, setStep, prevStep, data } = usePlan();
  const { t } = useI18n();
  const canGoBack = step > 2;

  return (
    <div className="flex min-h-dvh flex-col">
      <TopBar
        breadcrumb={data.plan.title || data.plan.idea.slice(0, 48)}
        center={<JourneySteps active={active} maxReachedStep={maxReachedStep} onSelectStep={setStep} />}
      />

      <main className="mx-auto flex w-full max-w-2xl flex-1 flex-col px-5 py-8 sm:px-8 sm:py-12">
        <form
          className="flex flex-1 flex-col justify-between"
          onSubmit={(e) => {
            e.preventDefault();
            if (!nextDisabled && showNext && onNext) onNext();
          }}
        >
          <div>{children}</div>

          {(showNext || (showBack && canGoBack)) && (
            <div className="mt-10 flex items-center justify-between border-t border-border pt-6">
              <div>
                {showBack && canGoBack && (
                  <Button type="button" variant="ghost" size="lg" onClick={prevStep} disabled={backDisabled}>
                    <ArrowLeftIcon className="size-4" />
                    {t.nav.back}
                  </Button>
                )}
              </div>
              <div>
                {showNext && (
                  <Button type="submit" size="lg" disabled={nextDisabled}>
                    {nextLabel ?? (
                      <>
                        {t.nav.next}
                        <ArrowRightIcon className="size-4" />
                      </>
                    )}
                  </Button>
                )}
              </div>
            </div>
          )}
        </form>
      </main>
    </div>
  );
}
