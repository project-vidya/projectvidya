import { useMutation } from "@tanstack/react-query";
import FileDown from "lucide-react-native/icons/file-down";
import { useTranslation } from "react-i18next";
import { Linking } from "react-native";
import { server } from "./server";
import { Button, ErrorLine } from "./ui";

/**
 * Opens a PDF in the phone's browser, by a link that the server gives for this login and that works once within five
 * minutes, so no file library is needed. `link` asks for it, in the language of the app.
 */
export function PdfButton({ link }: { link: (lang: "en" | "hi") => Promise<{ path: string }> }) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language === "hi" ? "hi" : "en";
  const m = useMutation({
    mutationFn: async () => {
      const { path } = await link(lang);
      await Linking.openURL(`${server}${path}`);
    },
  });
  return (
    <>
      <Button kind="quiet" icon={FileDown} text={m.isPending ? t("results.pdfOpening") : t("results.pdf")} busy={m.isPending} onPress={() => m.mutate()} />
      <ErrorLine error={m.error} />
    </>
  );
}
