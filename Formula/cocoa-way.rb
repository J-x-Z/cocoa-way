class CocoaWay < Formula
  desc "Native macOS Wayland compositor for running Linux apps"
  homepage "https://github.com/J-x-Z/cocoa-way"
  url "https://github.com/J-x-Z/cocoa-way/archive/refs/tags/v2.1.6.tar.gz"
  sha256 "553e70e71cfa04ab76a901d9baca910d6c340920cf84834a803296a42e940f26"
  license "GPL-3.0-only"
  head "https://github.com/J-x-Z/cocoa-way.git", branch: "main"

  depends_on "pkg-config" => :build
  depends_on "rust" => :build
  depends_on "libxkbcommon"
  depends_on :macos

  def install
    system "cargo", "install", *std_cargo_args
    if File.exist?("scripts/build-vm-helper.sh")
      system "bash", "scripts/build-vm-helper.sh", bin/"cocoa-way-vm"
    end
    system "bash", "scripts/bundle-example-resources.sh", share/"cocoa-way/container-images"
    (share/"cocoa-way/AetherGlass").install "src/container_mode/glass/LICENSE", "src/container_mode/glass/NOTICE"
  end

  def caveats
    <<~EOS
      Cocoa-Way runs Linux GUI applications and container desktops on macOS.

      Quick start:
        1. Start the compositor:
           cocoa-way

        2. Connect Linux clients via waypipe:
           brew install J-x-Z/tap/waypipe-darwin
           waypipe ssh user@linux-host <program>

      For more info: https://github.com/J-x-Z/cocoa-way
    EOS
  end

  test do
    assert_match "cocoa-way", shell_output("#{bin}/cocoa-way --help 2>&1")
    assert_match "applications", shell_output("#{bin}/cocoa-wayctl --help")
    assert_predicate bin/"cocoa-way-mcp", :executable?
    assert_predicate bin/"cocoa-way-vm", :executable? if build.head?
    assert_predicate share/"cocoa-way/AetherGlass/NOTICE", :file?
    assert_predicate share/"cocoa-way/container-images/examples/container-images/Containerfile.niri", :file?
    assert_predicate share/"cocoa-way/container-images/examples/container-images/cocoa-way-clipboard-relay", :executable?
  end
end
