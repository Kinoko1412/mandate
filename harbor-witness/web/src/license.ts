// Buy-license button state. Mirrors the contract: buy_license is refused while block time <= window_end
// (more witnesses can still commit, so the score is not final), and when the score is below min_score.
export type BuyState = { enabled: boolean; label: string; reason: string };

export const WINDOW_OPEN_REASON =
  'The event window is still open: more witnesses can still commit, so the score is not final. The contract accepts buy_license only after the window ends (block time > window_end).';

export function buyState(o: { sellable: boolean; windowClosed: boolean; bought: boolean; score: number; min: number }): BuyState {
  if (o.bought) return { enabled: false, label: 'License bought (simulated)', reason: '' };
  if (!o.windowClosed) return { enabled: false, label: 'Wait for the window to close', reason: WINDOW_OPEN_REASON };
  if (!o.sellable) return { enabled: false, label: 'Score too low to sell', reason: `Score ${o.score} is below the threshold ${o.min} (or there is no valid witness): the contract refuses the purchase.` };
  return { enabled: true, label: 'Buy license (local simulation)', reason: '' };
}
