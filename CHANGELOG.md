# Changelog

All notable changes to Rusty Casino will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Planned
- Sound effects for spins and wins
- High-score persistence

## [0.2.0] - 2026-12-01
### Added
- Guided intro tour highlighting the game elements with tooltips;
  can be skipped and reopened at any time.
- Language switcher (English/Deutsch) in the top-left corner.
- Version string in the bottom-right corner; clicking it opens
  this changelog.

## [0.1.0] - 2026-11-30
### Added
- One-armed bandit with three reels shuffling randomly on PLAY.
- Adjustable bet from 1 to 100 credits via a centered slider.
- Static slots: click a reel to lock it (red border); locked reels
  are not shuffled and lower the payout, and all locks reset once
  all three symbols match.
- WebAssembly build for the browser, deployed to GitHub Pages.
