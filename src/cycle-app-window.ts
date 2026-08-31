import { environment, showHUD } from "@raycast/api";
import { execFile } from "node:child_process";
import { join } from "node:path";

export type CycleDirection = "next" | "previous";

type CycleStatus = "OK" | "NO_FRONT_APP" | "NO_OTHER_WINDOW" | "FOREGROUND_DENIED" | "FAILED";

interface CycleResult {
  status: CycleStatus;
  message?: string;
}

export async function cycleAppWindow(direction: CycleDirection): Promise<void> {
  try {
    if (process.platform !== "win32") {
      await showHUD("App Window Cycler currently supports Windows only");
      return;
    }

    const result = await runWindowsCycle(direction);
    if (result.status !== "OK") {
      await showHUD(messageForResult(result));
    }
  } catch (error) {
    console.error("Failed to cycle application window", error);
    await showHUD(messageForError(error));
  }
}

async function runWindowsCycle(direction: CycleDirection): Promise<CycleResult> {
  const helperPath = join(environment.assetsPath, "app-window-cycler.exe");
  const { stdout, stderr } = await executeWindowsHelper(helperPath, direction);
  const jsonLine = stdout.trim().split(/\r?\n/).at(-1);

  if (!jsonLine) {
    throw new Error(stderr.trim() || "The Windows window helper returned no result.");
  }

  return JSON.parse(jsonLine) as CycleResult;
}

function executeWindowsHelper(
  helperPath: string,
  direction: CycleDirection,
): Promise<{ stdout: string; stderr: string }> {
  return new Promise((resolve, reject) => {
    execFile(
      helperPath,
      [direction],
      { encoding: "utf8", timeout: 2_000, windowsHide: true },
      (error, stdout, stderr) => {
        if (error) {
          reject(new Error(stderr.trim() || error.message));
          return;
        }

        resolve({ stdout, stderr });
      },
    );
  });
}

function messageForResult(result: CycleResult): string {
  switch (result.status) {
    case "NO_FRONT_APP":
      return "No active application window found";
    case "NO_OTHER_WINDOW":
      return "No other window in this application";
    case "FOREGROUND_DENIED":
      return "Windows blocked this app from taking focus";
    default:
      return result.message ? `Could not switch window: ${result.message}` : "Could not switch application window";
  }
}

function messageForError(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return `Could not switch application window: ${message}`;
}
