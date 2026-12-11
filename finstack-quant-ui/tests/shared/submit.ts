import { fireEvent, waitFor } from "@testing-library/react";
import { expect } from "vitest";
import { budget } from "./budget";

/**
 * Click a form's submit button once it is enabled. The finstack form disables
 * its submit button while validation runs and a click on a disabled button is
 * dropped, so the test waits for the enabled state instead of retrying the click.
 * @param button - The submit button.
 * @param timeout - Ceiling for the validation to settle, in milliseconds.
 */
export async function clickWhenEnabled(
  button: HTMLElement,
  timeout = budget(10000),
) {
  await waitFor(
    () => expect((button as HTMLButtonElement).disabled).toBe(false),
    { timeout },
  );
  fireEvent.click(button);
}
