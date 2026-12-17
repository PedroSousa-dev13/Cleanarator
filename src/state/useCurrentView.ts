import { useState } from "react";
import type { ViewId } from "./navigation";

export function useCurrentView(initial: ViewId = "dashboard") {
  const [current, setCurrent] = useState<ViewId>(initial);
  return { current, setCurrent };
}