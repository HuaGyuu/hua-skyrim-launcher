// Small probe used to verify the USVFS mapping produced by hua_launch_helper.
// It is not shipped with the launcher.
#include <windows.h>

#include <filesystem>
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>

namespace fs = std::filesystem;

namespace
{

std::string readFile(const fs::path& path)
{
  std::ifstream in(path, std::ios::binary);
  if (!in.is_open()) {
    return "<missing>";
  }
  return std::string((std::istreambuf_iterator<char>(in)),
                     std::istreambuf_iterator<char>());
}

void writeFile(const fs::path& path, const std::string& content)
{
  fs::create_directories(path.parent_path());
  std::ofstream out(path, std::ios::binary | std::ios::trunc);
  out << content;
}

}  // namespace

int wmain(int argc, wchar_t** argv)
{
  if (argc < 4) {
    return 2;
  }
  const fs::path base = argv[1];
  const fs::path docs = argv[2];
  const fs::path output = argv[3];
  const fs::path data = base / L"Data";
  const fs::path myGames = docs / L"My Games" / L"Skyrim Special Edition";
  const fs::path virtualSaves = myGames / L"Saves" / L"__HUA_test__";

  std::ostringstream log;
  log << "override=" << readFile(data / L"override.txt") << "\n";
  log << "only_mod2=" << readFile(data / L"only_mod2.txt") << "\n";
  log << "base_only=" << readFile(data / L"base_only.txt") << "\n";
  log << "rootfile=" << readFile(base / L"rootfile.txt") << "\n";
  log << "ini=" << readFile(myGames / L"Skyrim.ini") << "\n";
  log << "save_instance=" << readFile(virtualSaves / L"instance.ess") << "\n";
  log << "saves_entries=";
  std::error_code ec;
  for (const auto& entry : fs::directory_iterator(virtualSaves, ec)) {
    log << entry.path().filename().string() << ";";
  }
  log << "\n";

  writeFile(data / L"written.txt", "WRITTEN_DATA");
  writeFile(data / L"SKSE" / L"Plugins" / L"nested.txt", "WRITTEN_NESTED");
  writeFile(base / L"rootwritten.txt", "WRITTEN_ROOT");
  writeFile(myGames / L"Skyrim.ini", "INSTANCE_INI_EDITED");
  writeFile(virtualSaves / L"new_save.ess", "NEW_SAVE");

  std::ofstream out(output, std::ios::binary | std::ios::trunc);
  out << log.str();
  return 0;
}
