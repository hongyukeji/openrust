fn main() {
    println!("cargo::rerun-if-changed=resources/assets");
    // 新增或移除迁移文件也要重新展开编译期清单。
    println!("cargo::rerun-if-changed=database/migrations");
}
