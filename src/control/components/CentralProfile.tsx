import { ArrowUpRight, UserCircle } from "@phosphor-icons/react";
import { useState } from "react";
import type { CentralProfile } from "../../shared/bindings";
import { t } from "../../shared/i18n";
import { updateProfile, useCentralProfile } from "../centralProfile";
import { Button } from "./Button";
import { SettingRow } from "./Card";

function Avatar({ profile }: { profile: CentralProfile }) {
  const [failed, setFailed] = useState(false);
  return (
    <span className="cc-profile-avatar" aria-hidden="true">
      {profile.avatar?.startsWith("data:image/") && !failed ? (
        <img src={profile.avatar} alt="" onError={() => setFailed(true)} />
      ) : (
        profile.username.charAt(0).toUpperCase()
      )}
    </span>
  );
}

export function SidebarProfile() {
  const profile = useCentralProfile((state) => state.profile);
  if (!profile) return null;
  return (
    <div className="cc-sidebar-profile">
      <Avatar profile={profile} />
      <span title={`@${profile.username}`}>@{profile.username}</span>
    </div>
  );
}

export function ProfileSetting() {
  const { profile, pending, error } = useCentralProfile();
  const waiting = pending === "signIn";
  const signOut = profile || waiting || error === "load" || error === "signOut";
  let label = t("profile.signIn");
  if (pending === "load") label = t("profile.loading");
  else if (waiting) label = t("settings.cancel");
  else if (profile) label = t("profile.signOut");
  else if (signOut) label = t("profile.remove");

  return (
    <div className="cc-profile-setting" aria-live="polite">
      <SettingRow
        icon={profile ? <Avatar profile={profile} /> : <UserCircle size={24} />}
        title={profile ? `@${profile.username}` : t("profile.title")}
        meta={<span className="cc-profile-label">{t("profile.optional")}</span>}
        help={waiting ? t("profile.waiting") : profile ? t("profile.connected") : t("profile.help")}
      >
        <Button
          disabled={pending === "load" || pending === "signOut"}
          onClick={() => void updateProfile(signOut ? "signOut" : "signIn")}
        >
          {label}
          {!signOut && !pending && <ArrowUpRight size={14} aria-hidden="true" />}
        </Button>
      </SettingRow>
      {error && (
        <div className="cc-inline-error is-flush" role="alert">
          {t(`profile.error.${error}`)}
        </div>
      )}
    </div>
  );
}
