import type { GuideId } from './guide';

let open = $state(false);
let active = $state<GuideId>('canal');

export const guide = {
  get open(): boolean {
    return open;
  },
  get active(): GuideId {
    return active;
  },
  show(id: GuideId = 'canal'): void {
    active = id;
    open = true;
  },
  close(): void {
    open = false;
  },
  setActive(id: GuideId): void {
    active = id;
  }
};
