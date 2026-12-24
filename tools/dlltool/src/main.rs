// What rustc asks of dlltool for a windows-gnu target: an import library from a .def file.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).unwrap_or_else(|| panic!("no {n}")).clone();
    let mut def = std::fs::read_to_string(get("-d")).unwrap();
    if !def.starts_with("LIBRARY") { def = format!("LIBRARY {}\n{def}", get("-D")); }
    let lib = implib::ImportLibrary::new(&def, implib::MachineType::AMD64, implib::Flavor::Gnu).unwrap();
    lib.write_to(&mut std::fs::File::create(get("-l")).unwrap()).unwrap();
}
