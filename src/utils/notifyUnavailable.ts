import { notifications } from "@mantine/notifications";
import i18n from "i18next";

/** Clicking a board-only feature outside a board tab should say so, not do nothing. */
export function notifyUnavailable(feature: string) {
  notifications.show({
    title: i18n.t("Notifications.NotAvailableTitle"),
    message: i18n.t("Notifications.NotAvailableMessage", { feature }),
    color: "orange",
  });
}
