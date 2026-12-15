import { create } from "zustand";
import type { CentralProfile } from "../shared/bindings";
import { ipc } from "../shared/ipc";
import { reportFailure } from "../shared/logging";

const actions = {
  load: ipc.centralProfile,
  signIn: ipc.centralSignIn,
  signOut: ipc.centralSignOut,
};

type Action = keyof typeof actions;

interface ProfileState {
  profile: CentralProfile | null;
  pending: Action | null;
  error: Action | null;
}

export const useCentralProfile = create<ProfileState>(() => ({
  profile: null,
  pending: "load",
  error: null,
}));

// A browser reply can outlive the Settings page or arrive after cancellation.
let request = 0;
export async function updateProfile(action: Action) {
  const current = ++request;
  useCentralProfile.setState({ pending: action, error: null });
  try {
    const profile = await actions[action]();
    if (current === request) {
      useCentralProfile.setState({ profile, pending: null });
    }
  } catch (reason) {
    if (current !== request) return;
    reportFailure(`central profile (${action})`, reason);
    useCentralProfile.setState({ pending: null, error: action });
  }
}
