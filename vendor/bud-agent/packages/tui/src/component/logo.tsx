import { TextAttributes } from "@opentui/core"
import { useTheme } from "../context/theme"

export function Logo() {
  const theme = useTheme()
  return <text fg={theme.text.base} attributes={TextAttributes.BOLD} selectable={false}>BUD</text>
}
