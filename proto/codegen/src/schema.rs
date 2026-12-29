use std::path::Path;

use prost_types::{DescriptorProto, FileDescriptorProto, FileDescriptorSet};

use crate::Result;

/// The feature's file and everything it imports, checked for what the generators rely on.
pub fn load(folder: &Path, feature: &str) -> Result<FileDescriptorSet> {
    let name = format!("{feature}.proto");
    let files = protox::compile([&name], [folder]).map_err(|error| describe(&name, error))?;
    let file = find(&files, feature);

    let package = format!("foundation.{feature}.v1");
    if file.package() != package {
        return Err(format!("{name}: the package must be {package}").into());
    }
    let java_package = format!("app.foundation.proto.{feature}");
    if file.options.as_ref().map(|options| options.java_package()) != Some(java_package.as_str()) {
        return Err(
            format!("{name}: add this line: option java_package = \"{java_package}\";").into(),
        );
    }
    for message in &file.message_type {
        check_names(&name, message)?;
    }
    for service in &file.service {
        for method in &service.method {
            if method.client_streaming() || method.server_streaming() {
                return Err(format!(
                    "{name}: {} uses streaming, which isn't supported",
                    method.name()
                )
                .into());
            }
        }
    }
    Ok(files)
}

/// The feature a file such as `notes.proto` belongs to.
pub fn feature_of(file: &FileDescriptorProto) -> &str {
    file.name().trim_end_matches(".proto")
}

pub fn find<'a>(files: &'a FileDescriptorSet, feature: &str) -> &'a FileDescriptorProto {
    files
        .file
        .iter()
        .find(|file| feature_of(file) == feature)
        .expect("the feature's own file was compiled")
}

fn describe(name: &str, error: protox::Error) -> String {
    let place = error.file().unwrap_or(name).to_owned();
    // The debug form adds the line and column when the parser knows them.
    let detail = format!("{error:?}");
    if detail.starts_with(&place) {
        detail
    } else {
        format!("{place}: {detail}")
    }
}

/// Wire gives a field such as `string string = 1` a long made-up name, so those are refused.
fn check_names(file: &str, message: &DescriptorProto) -> Result<()> {
    for field in &message.field {
        let scalar = field
            .r#type()
            .as_str_name()
            .trim_start_matches("TYPE_")
            .to_lowercase();
        let kind = field
            .type_name()
            .rsplit('.')
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or(&scalar);
        if field.name() == kind {
            let field = format!("{}.{}", message.name(), field.name());
            return Err(format!(
                "{file}: {field} has the same name as its type. Choose another name."
            )
            .into());
        }
    }
    message
        .nested_type
        .iter()
        .try_for_each(|nested| check_names(file, nested))
}
