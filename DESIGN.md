---
name: Split Screen
description: The project mark, desktop installer and documentation for iPadOS on the Switch OLED.
colors:
  plum: "#211D2B"
  surface: "#2D2637"
  sidebar: "#382D44"
  selection: "#45374F"
  rule: "#51445D"
  ink: "#FCF5FF"
  secondary-text: "#C6B8D1"
  rose: "#E9BDDF"
  on-rose: "#312139"
  illustration-light: "#5B4168"
  light-paper: "#FBF7FC"
  light-ink: "#302434"
  light-accent: "#78486E"
typography:
  home-title:
    fontFamily: "Barlow, system-ui, sans-serif"
    fontSize: "clamp(2.4rem, 5.5vw, 4rem)"
    fontWeight: 600
  page-title:
    fontFamily: "Barlow, system-ui, sans-serif"
    fontSize: "clamp(2.25rem, 5vw, 3.25rem)"
    fontWeight: 600
  introduction:
    fontFamily: "Barlow, system-ui, sans-serif"
    fontSize: "1.12rem"
  heading:
    fontSize: "1.75rem"
    fontFamily: "Barlow, system-ui, sans-serif"
    fontWeight: 600
    lineHeight: 1.08
    letterSpacing: "-0.035em"
  body:
    fontFamily: "Barlow, system-ui, sans-serif"
    fontSize: "17px"
    lineHeight: 1.65
rounded:
  inline-code: "5px"
  control: "8px"
  panel: "10px"
  illustration: "16px"
  introduction: "20px"
components:
  primary-button:
    backgroundColor: "{colors.rose}"
    textColor: "{colors.on-rose}"
    rounded: "{rounded.control}"
  selected-row:
    backgroundColor: "{colors.selection}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
---

# Split Screen

The project mark has three detached pieces. A rose display sits between pearl rails on a plum tile.
The README and desktop installer use `.github/logo.svg`. At 16 px the favicon uses a straight screen and solid rails.

The docs open in dark mode. Keep the handset beside the introduction on wide screens and below it on phones.
Rose links lead to the installation guide and the three pages about the port. Keep the reading column narrow enough to
follow a step while looking up at the console.

The desktop installer uses the system font. Its sidebar holds the icon and wizard steps. Keep the current step and
selected microSD recognizable by shape as well as colour. Simulation scenarios and the appearance switch live under
**Simulation options** in the title bar.
