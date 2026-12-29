use std::collections::HashMap;
use std::vec;
use std::vec::Vec;

use crate::code_section::{CodeSection, FuncEntry};
use crate::constant_pool::{ConstEntry, ConstantPool};
use crate::container::Container;
use crate::debug_section::{
    DebugSection, EnumDefEntry, FuncNameEntry, LineMapEntry, ReadOnlyVarEntry, SourceFileEntry,
    StringLayoutEntry, TaskNameEntry, VarNameEntry,
};
use crate::header::FileHeader;
use crate::id_types::{FunctionId, InstanceId, TaskId, VarIndex};
use crate::object_table::ObjectTable;
use crate::task_table::{ProgramInstanceEntry, TaskEntry, TaskTable};
use crate::task_type::TaskType;
use crate::type_section::{ArrayDescriptor, FbTypeDescriptor, TypeSection, UserFbDescriptor};

/// Deduplication key for array descriptors: every field of an
/// [`ArrayDescriptor`].
type ArrayDescriptorKey = (u8, u32, u16, u32);

/// Fluent builder for constructing a [`Container`].
pub struct ContainerBuilder {
    num_variables: u16,
    max_stack_depth: u16,
    max_call_depth: u16,
    data_region_bytes: u32,
    num_temp_bufs: u16,
    max_temp_buf_bytes: u32,
    constant_pool: ConstantPool,
    functions: Vec<FuncEntry>,
    bytecode: Vec<u8>,
    tasks: Vec<TaskEntry>,
    programs: Vec<ProgramInstanceEntry>,
    shared_globals_size: u16,
    init_function_id: FunctionId,
    entry_function_id: FunctionId,
    fb_types: Vec<FbTypeDescriptor>,
    array_descriptors: Vec<ArrayDescriptor>,
    array_descriptor_cache: HashMap<ArrayDescriptorKey, u16>,
    user_fb_types: Vec<UserFbDescriptor>,
    object_table: ObjectTable,
    debug_var_names: Vec<VarNameEntry>,
    debug_func_names: Vec<FuncNameEntry>,
    debug_line_map: Vec<LineMapEntry>,
    debug_string_layouts: Vec<StringLayoutEntry>,
    debug_source_files: Vec<SourceFileEntry>,
    debug_enum_defs: Vec<EnumDefEntry>,
    debug_read_only_vars: Option<Vec<ReadOnlyVarEntry>>,
    debug_task_names: Vec<TaskNameEntry>,
}

impl ContainerBuilder {
    pub fn new() -> Self {
        ContainerBuilder {
            num_variables: 0,
            max_stack_depth: 0,
            max_call_depth: 0,
            data_region_bytes: 0,
            num_temp_bufs: 0,
            max_temp_buf_bytes: 0,
            constant_pool: ConstantPool::default(),
            functions: Vec::new(),
            bytecode: Vec::new(),
            tasks: Vec::new(),
            programs: Vec::new(),
            shared_globals_size: 0,
            init_function_id: FunctionId::INIT,
            entry_function_id: FunctionId::INIT,
            fb_types: Vec::new(),
            array_descriptors: Vec::new(),
            array_descriptor_cache: HashMap::new(),
            user_fb_types: Vec::new(),
            object_table: ObjectTable::default(),
            debug_var_names: Vec::new(),
            debug_func_names: Vec::new(),
            debug_line_map: Vec::new(),
            debug_string_layouts: Vec::new(),
            debug_source_files: Vec::new(),
            debug_enum_defs: Vec::new(),
            debug_read_only_vars: None,
            debug_task_names: Vec::new(),
        }
    }

    /// Sets the total number of variable table entries.
    pub fn num_variables(mut self, n: u16) -> Self {
        self.num_variables = n;
        self
    }

    /// Sets the total size of the unified data region in bytes.
    pub fn data_region_bytes(mut self, n: u32) -> Self {
        self.data_region_bytes = n;
        self
    }

    /// Sets the number of temporary buffers for string operations.
    pub fn num_temp_bufs(mut self, n: u16) -> Self {
        self.num_temp_bufs = n;
        self
    }

    /// Sets the size of the largest temporary buffer in bytes.
    pub fn max_temp_buf_bytes(mut self, n: u32) -> Self {
        self.max_temp_buf_bytes = n;
        self
    }

    /// Adds an i32 constant to the constant pool.
    pub fn add_i32_constant(mut self, value: i32) -> Self {
        self.constant_pool.push(ConstEntry::i32(value));
        self
    }

    /// Adds an f32 constant to the constant pool.
    pub fn add_f32_constant(mut self, value: f32) -> Self {
        self.constant_pool.push(ConstEntry::f32(value));
        self
    }

    /// Adds an f64 constant to the constant pool.
    pub fn add_f64_constant(mut self, value: f64) -> Self {
        self.constant_pool.push(ConstEntry::f64(value));
        self
    }

    /// Adds a string constant (Latin-1 bytes) to the constant pool.
    pub fn add_str_constant(mut self, value: &[u8]) -> Self {
        self.constant_pool.push(ConstEntry::string(value.to_vec()));
        self
    }

    /// Adds a wide-string (WSTRING) constant to the constant pool. `value`
    /// is the raw UTF-16LE byte payload (two bytes per code unit).
    pub fn add_wstr_constant(mut self, value: &[u8]) -> Self {
        self.constant_pool.push(ConstEntry::wstring(value.to_vec()));
        self
    }

    /// Adds an i64 constant to the constant pool.
    pub fn add_i64_constant(mut self, value: i64) -> Self {
        self.constant_pool.push(ConstEntry::i64(value));
        self
    }

    /// Adds a function with the given bytecode.
    pub fn add_function(
        mut self,
        function_id: FunctionId,
        bytecode: &[u8],
        max_stack_depth: u16,
        num_locals: u16,
        num_params: u16,
    ) -> Self {
        let offset = self.bytecode.len() as u32;
        self.functions.push(FuncEntry {
            function_id,
            code_offset: offset,
            code_length: bytecode.len() as u32,
            max_stack_depth,
            num_locals,
            num_params,
        });
        self.bytecode.extend_from_slice(bytecode);

        if max_stack_depth > self.max_stack_depth {
            self.max_stack_depth = max_stack_depth;
        }
        self
    }

    /// Adds a task entry to the task table.
    pub fn add_task(mut self, task: TaskEntry) -> Self {
        self.tasks.push(task);
        self
    }

    /// Adds a program instance entry to the task table.
    pub fn add_program_instance(mut self, program: ProgramInstanceEntry) -> Self {
        self.programs.push(program);
        self
    }

    /// Sets the shared globals size in the task table.
    pub fn shared_globals_size(mut self, size: u16) -> Self {
        self.shared_globals_size = size;
        self
    }

    /// Sets the worst-case call depth (longest path through the static
    /// call graph, counting the entry frame).
    ///
    /// Codegen computes this from the program's CALL / user-FB_CALL
    /// edges and passes the result here so `VmReady::start` can
    /// reject containers that exceed the embedder's frame buffer
    /// before any init code runs.
    ///
    /// Default `0` means "not computed" — `VmReady::start` skips the
    /// check, preserving backward compatibility with hand-built test
    /// containers.
    pub fn max_call_depth(mut self, depth: u16) -> Self {
        self.max_call_depth = depth;
        self
    }

    /// Sets the init function ID for the default synthesized program instance.
    pub fn init_function_id(mut self, id: FunctionId) -> Self {
        self.init_function_id = id;
        self
    }

    /// Sets the entry (scan) function ID for the default synthesized program instance.
    pub fn entry_function_id(mut self, id: FunctionId) -> Self {
        self.entry_function_id = id;
        self
    }

    /// Adds a variable name entry to the debug section.
    pub fn add_var_name(mut self, entry: VarNameEntry) -> Self {
        self.debug_var_names.push(entry);
        self
    }

    /// Adds a function name entry to the debug section.
    pub fn add_func_name(mut self, entry: FuncNameEntry) -> Self {
        self.debug_func_names.push(entry);
        self
    }

    /// Adds a source-map entry to the debug section.
    pub fn add_line_map_entry(mut self, entry: LineMapEntry) -> Self {
        self.debug_line_map.push(entry);
        self
    }

    /// Adds a source file entry to the debug section's SOURCE_FILE_TABLE
    /// (tag 6). The position in insertion order is the entry's `file_id`,
    /// referenced by [`LineMapEntry::file_id`].
    pub fn add_source_file(mut self, entry: SourceFileEntry) -> Self {
        self.debug_source_files.push(entry);
        self
    }

    /// Adds multiple source file entries in order. The first entry has
    /// `file_id = 0`, the second `file_id = 1`, and so on.
    pub fn add_source_files<I>(mut self, entries: I) -> Self
    where
        I: IntoIterator<Item = SourceFileEntry>,
    {
        self.debug_source_files.extend(entries);
        self
    }

    /// Adds an enumeration definition entry to the debug section.
    pub fn add_enum_def(mut self, entry: EnumDefEntry) -> Self {
        self.debug_enum_defs.push(entry);
        self
    }

    /// Records `entries`, which may be none, as the variables nothing outside
    /// the program may write (debug section Tag 11). A container built
    /// without them records nothing of which variables are read-only.
    pub fn read_only_vars(mut self, entries: Vec<ReadOnlyVarEntry>) -> Self {
        self.debug_read_only_vars = Some(entries);
        self
    }

    /// Adds a task's name to the debug section (Tag 13).
    pub fn add_task_name(mut self, entry: TaskNameEntry) -> Self {
        self.debug_task_names.push(entry);
        self
    }

    /// Adds a STRING variable layout entry to the debug section.
    pub fn add_string_layout(mut self, entry: StringLayoutEntry) -> Self {
        self.debug_string_layouts.push(entry);
        self
    }

    /// Adds an FB type descriptor to the type section.
    pub fn add_fb_type(mut self, desc: FbTypeDescriptor) -> Self {
        self.fb_types.push(desc);
        self
    }

    /// Adds a user-defined FB descriptor to the type section.
    pub fn add_user_fb_type(mut self, desc: UserFbDescriptor) -> Self {
        self.user_fb_types.push(desc);
        self
    }

    /// Sets the object table of the type section: each variable a reference
    /// can name.
    pub fn object_table(mut self, table: ObjectTable) -> Self {
        self.object_table = table;
        self
    }

    /// Adds an array descriptor to the type section, deduplicating
    /// identical descriptors.
    ///
    /// Returns the descriptor index (for use in `LOAD_ARRAY`/`STORE_ARRAY` opcodes).
    /// For STRING arrays, `element_extra` holds the max string length. The
    /// elements are packed back to back, at the element type's natural stride.
    pub fn add_array_descriptor(
        &mut self,
        element_type: u8,
        total_elements: u32,
        element_extra: u16,
    ) -> u16 {
        self.add_descriptor(ArrayDescriptor::new(
            element_type,
            total_elements,
            element_extra,
        ))
    }

    /// Adds a STRING/WSTRING array descriptor whose elements are
    /// `element_stride` bytes apart, deduplicating identical descriptors.
    ///
    /// Used for a STRING field of each element of an array of structures,
    /// where `element_stride` is the size of one structure (ADR-0054). It
    /// must be at least the size of one string element.
    pub fn add_strided_array_descriptor(
        &mut self,
        element_type: u8,
        total_elements: u32,
        element_extra: u16,
        element_stride: u32,
    ) -> u16 {
        let desc = ArrayDescriptor {
            element_type,
            total_elements,
            element_extra,
            element_stride,
        };
        debug_assert!(desc.validate().is_ok(), "invalid stride: {desc:?}");
        self.add_descriptor(desc)
    }

    /// The array descriptors added so far, by index.
    pub fn array_descriptors(&self) -> &[ArrayDescriptor] {
        &self.array_descriptors
    }

    fn add_descriptor(&mut self, desc: ArrayDescriptor) -> u16 {
        let key = (
            desc.element_type,
            desc.total_elements,
            desc.element_extra,
            desc.element_stride,
        );
        if let Some(&index) = self.array_descriptor_cache.get(&key) {
            return index;
        }
        let index = self.array_descriptors.len() as u16;
        self.array_descriptors.push(desc);
        self.array_descriptor_cache.insert(key, index);
        index
    }

    /// Builds the container, computing header fields from the added data.
    ///
    /// If no tasks have been added, synthesizes a default freewheeling task
    /// with a single program instance that covers all variables.
    pub fn build(self) -> Container {
        let constant_pool = self.constant_pool;
        let code = CodeSection {
            functions: self.functions,
            bytecode: self.bytecode,
        };

        // Build type section if there are any type descriptors.
        let type_section = if !self.fb_types.is_empty()
            || !self.array_descriptors.is_empty()
            || !self.user_fb_types.is_empty()
            || !self.object_table.is_empty()
        {
            Some(TypeSection {
                fb_types: self.fb_types,
                array_descriptors: self.array_descriptors,
                user_fb_types: self.user_fb_types,
                object_table: self.object_table,
            })
        } else {
            None
        };

        let task_table = if self.tasks.is_empty() {
            // Synthesize a default freewheeling task and program instance
            let default_task = TaskEntry {
                task_id: TaskId::DEFAULT,
                priority: 0,
                task_type: TaskType::Freewheeling,
                flags: 0x01, // enabled
                interval_us: 0,
                single_var_index: VarIndex::NO_SINGLE_VAR,
                watchdog_us: 0,
                input_image_offset: 0,
                output_image_offset: 0,
                reserved: [0; 4],
            };
            let default_program = ProgramInstanceEntry {
                instance_id: InstanceId::DEFAULT,
                task_id: TaskId::DEFAULT,
                entry_function_id: self.entry_function_id,
                var_table_offset: 0,
                var_table_count: self.num_variables,
                fb_instance_offset: 0,
                fb_instance_count: 0,
                init_function_id: self.init_function_id,
            };
            TaskTable {
                shared_globals_size: self.shared_globals_size,
                tasks: vec![default_task],
                programs: vec![default_program],
            }
        } else {
            TaskTable {
                shared_globals_size: self.shared_globals_size,
                tasks: self.tasks,
                programs: self.programs,
            }
        };

        let debug_section = if self.debug_var_names.is_empty()
            && self.debug_func_names.is_empty()
            && self.debug_line_map.is_empty()
            && self.debug_string_layouts.is_empty()
            && self.debug_source_files.is_empty()
            && self.debug_enum_defs.is_empty()
            && self.debug_read_only_vars.is_none()
            && self.debug_task_names.is_empty()
        {
            None
        } else {
            let mut line_map = self.debug_line_map;
            crate::debug_section::sort_line_map(&mut line_map);
            Some(DebugSection {
                var_names: self.debug_var_names,
                func_names: self.debug_func_names,
                line_map,
                string_layouts: self.debug_string_layouts,
                source_files: self.debug_source_files,
                enum_defs: self.debug_enum_defs,
                read_only_vars: self.debug_read_only_vars,
                task_names: self.debug_task_names,
            })
        };

        let header = FileHeader {
            num_variables: self.num_variables,
            max_stack_depth: self.max_stack_depth,
            max_call_depth: self.max_call_depth,
            data_region_bytes: self.data_region_bytes,
            num_temp_bufs: self.num_temp_bufs,
            max_temp_buf_bytes: self.max_temp_buf_bytes,
            num_functions: code.functions.len() as u16,
            ..FileHeader::default()
        };

        Container {
            header,
            task_table,
            type_section,
            constant_pool,
            code,
            debug_section,
        }
    }
}

impl Default for ContainerBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id_types::ConstantIndex;
    use crate::id_types::{SourceColumn, SourceFileId, SourceLine};
    use crate::test_support::{steel_thread_bytecode, steel_thread_single_function_container};
    use crate::FieldType;
    use std::vec;
    use std::vec::Vec;

    #[test]
    fn builder_when_steel_thread_program_then_builds_valid_container() {
        let bytecode = steel_thread_bytecode();
        let container = steel_thread_single_function_container();

        assert_eq!(container.header.num_variables, 2);
        assert_eq!(container.header.max_stack_depth, 2);
        assert_eq!(container.header.num_functions, 1);

        // Verify synthesized default task table
        assert_eq!(container.task_table.shared_globals_size, 0);
        assert_eq!(container.task_table.tasks.len(), 1);
        assert_eq!(container.task_table.tasks[0].task_id, TaskId::DEFAULT);
        assert_eq!(container.task_table.tasks[0].priority, 0);
        assert_eq!(
            container.task_table.tasks[0].task_type,
            TaskType::Freewheeling
        );
        assert_eq!(container.task_table.tasks[0].flags, 0x01);
        assert_eq!(container.task_table.tasks[0].interval_us, 0);
        assert_eq!(
            container.task_table.tasks[0].single_var_index,
            VarIndex::NO_SINGLE_VAR
        );
        assert_eq!(container.task_table.tasks[0].watchdog_us, 0);
        assert_eq!(container.task_table.programs.len(), 1);
        assert_eq!(
            container.task_table.programs[0].instance_id,
            InstanceId::DEFAULT
        );
        assert_eq!(container.task_table.programs[0].task_id, TaskId::DEFAULT);
        assert_eq!(
            container.task_table.programs[0].entry_function_id,
            FunctionId::INIT
        );
        assert_eq!(container.task_table.programs[0].var_table_offset, 0);
        assert_eq!(container.task_table.programs[0].var_table_count, 2);
        assert_eq!(container.task_table.programs[0].fb_instance_offset, 0);
        assert_eq!(container.task_table.programs[0].fb_instance_count, 0);

        assert_eq!(
            container
                .constant_pool
                .get_i32(ConstantIndex::new(0))
                .unwrap(),
            10
        );
        assert_eq!(
            container
                .constant_pool
                .get_i32(ConstantIndex::new(1))
                .unwrap(),
            32
        );
        assert_eq!(container.code.functions.len(), 1);
        assert_eq!(
            container
                .code
                .get_function_bytecode(FunctionId::INIT)
                .unwrap(),
            bytecode.as_slice()
        );

        // No type section when no FB types or array descriptors added
        assert!(container.type_section.is_none());
    }

    #[test]
    fn builder_when_max_call_depth_set_then_propagates_to_header() {
        let container = ContainerBuilder::new()
            .num_variables(0)
            .max_call_depth(17)
            .build();
        assert_eq!(container.header.max_call_depth, 17);
    }

    #[test]
    fn builder_when_max_call_depth_unset_then_header_default_is_zero() {
        let container = ContainerBuilder::new().num_variables(0).build();
        assert_eq!(container.header.max_call_depth, 0);
    }

    #[test]
    fn builder_add_array_descriptor_when_unique_then_assigns_sequential_indices() {
        let mut builder = ContainerBuilder::new();
        let idx0 = builder.add_array_descriptor(0, 10, 0); // I32, 10 elements
        let idx1 = builder.add_array_descriptor(5, 100, 0); // F64, 100 elements
        assert_eq!(idx0, 0);
        assert_eq!(idx1, 1);

        let container = builder.num_variables(0).build();
        let ts = container.type_section.unwrap();
        assert_eq!(ts.array_descriptors.len(), 2);
        assert_eq!(ts.array_descriptors[0].element_type, 0);
        assert_eq!(ts.array_descriptors[0].total_elements, 10);
        assert_eq!(ts.array_descriptors[1].element_type, 5);
        assert_eq!(ts.array_descriptors[1].total_elements, 100);
    }

    #[test]
    fn builder_add_array_descriptor_when_duplicate_then_returns_same_index() {
        let mut builder = ContainerBuilder::new();
        let idx0 = builder.add_array_descriptor(0, 10, 0);
        let idx1 = builder.add_array_descriptor(0, 10, 0); // identical
        let idx2 = builder.add_array_descriptor(0, 20, 0); // different size
        assert_eq!(idx0, 0);
        assert_eq!(idx1, 0); // deduplicated
        assert_eq!(idx2, 1); // new

        let container = builder.num_variables(0).build();
        let ts = container.type_section.unwrap();
        assert_eq!(ts.array_descriptors.len(), 2);
    }

    #[test]
    fn array_descriptors_when_added_with_duplicate_then_each_once_by_index() {
        let mut builder = ContainerBuilder::new();
        builder.add_array_descriptor(0, 10, 0);
        builder.add_array_descriptor(5, 100, 0);
        builder.add_array_descriptor(0, 10, 0);

        assert_eq!(
            builder.array_descriptors(),
            &[
                ArrayDescriptor::new(0, 10, 0),
                ArrayDescriptor::new(5, 100, 0)
            ]
        );
    }

    #[test]
    fn builder_add_strided_array_descriptor_when_stride_differs_then_separate_index() {
        let string = FieldType::String as u8;
        let mut builder = ContainerBuilder::new();
        let natural = builder.add_array_descriptor(string, 6, 10);
        let strided = builder.add_strided_array_descriptor(string, 6, 10, 64);
        let strided_again = builder.add_strided_array_descriptor(string, 6, 10, 64);
        assert_eq!(natural, 0);
        assert_eq!(strided, 1);
        assert_eq!(strided_again, 1); // deduplicated

        let container = builder.num_variables(0).build();
        let ts = container.type_section.unwrap();
        assert_eq!(ts.array_descriptors[1].element_stride(), 64);
    }

    #[test]
    fn builder_when_add_line_map_entry_then_included_in_debug_section() {
        use crate::debug_section::LineMapEntry;

        let entry = LineMapEntry {
            function_id: FunctionId::INIT,
            bytecode_offset: 4,
            file_id: SourceFileId::new(0),
            source_line: SourceLine::new(12),
            source_column: SourceColumn::new(3),
        };

        let container = ContainerBuilder::new()
            .num_variables(0)
            .add_function(FunctionId::INIT, &[0x8C], 0, 0, 0)
            .add_line_map_entry(entry)
            .build();

        let debug = container.debug_section.unwrap();
        assert_eq!(debug.line_map.len(), 1);
        assert_eq!(debug.line_map[0], entry);
    }

    #[test]
    fn builder_when_line_map_entries_unsorted_then_build_sorts_them() {
        use crate::debug_section::LineMapEntry;

        let entries = [
            LineMapEntry {
                function_id: FunctionId::SCAN,
                bytecode_offset: 4,
                file_id: SourceFileId::new(0),
                source_line: SourceLine::new(30),
                source_column: SourceColumn::new(1),
            },
            LineMapEntry {
                function_id: FunctionId::INIT,
                bytecode_offset: 8,
                file_id: SourceFileId::new(0),
                source_line: SourceLine::new(20),
                source_column: SourceColumn::new(1),
            },
            LineMapEntry {
                function_id: FunctionId::INIT,
                bytecode_offset: 0,
                file_id: SourceFileId::new(0),
                source_line: SourceLine::new(10),
                source_column: SourceColumn::new(1),
            },
        ];

        let container = ContainerBuilder::new()
            .num_variables(0)
            .add_function(FunctionId::INIT, &[0x8C], 0, 0, 0)
            .add_line_map_entry(entries[0])
            .add_line_map_entry(entries[1])
            .add_line_map_entry(entries[2])
            .build();

        let debug = container.debug_section.unwrap();
        let keys: Vec<_> = debug
            .line_map
            .iter()
            .map(|e| (e.function_id.raw(), e.bytecode_offset))
            .collect();
        assert_eq!(keys, vec![(0, 0), (0, 8), (1, 4)]);
    }

    #[test]
    fn builder_when_add_source_file_then_included_in_debug_section() {
        use crate::debug_section::{SourceFileEntry, SOURCE_FILE_HASH_LEN};

        let hash_a = *blake3::hash(b"PROGRAM a; END_PROGRAM").as_bytes();
        let hash_b = [0u8; SOURCE_FILE_HASH_LEN];

        let container = ContainerBuilder::new()
            .num_variables(0)
            .add_function(FunctionId::INIT, &[0x8C], 0, 0, 0)
            .add_source_file(SourceFileEntry {
                path: "a.st".into(),
                content_hash: hash_a,
            })
            .add_source_file(SourceFileEntry {
                path: "b.st".into(),
                content_hash: hash_b,
            })
            .build();

        let debug = container.debug_section.unwrap();
        assert_eq!(debug.source_files.len(), 2);
        // Insertion order = file_id order (a → 0, b → 1).
        assert_eq!(debug.source_files[0].path, "a.st");
        assert_eq!(debug.source_files[0].content_hash, hash_a);
        assert_eq!(debug.source_files[1].path, "b.st");
    }

    #[test]
    fn builder_when_add_source_files_iter_then_preserves_order() {
        use crate::debug_section::{SourceFileEntry, SOURCE_FILE_HASH_LEN};

        let entries = vec![
            SourceFileEntry {
                path: "one.st".into(),
                content_hash: [1u8; SOURCE_FILE_HASH_LEN],
            },
            SourceFileEntry {
                path: "two.st".into(),
                content_hash: [2u8; SOURCE_FILE_HASH_LEN],
            },
            SourceFileEntry {
                path: "three.st".into(),
                content_hash: [3u8; SOURCE_FILE_HASH_LEN],
            },
        ];

        let container = ContainerBuilder::new()
            .num_variables(0)
            .add_function(FunctionId::INIT, &[0x8C], 0, 0, 0)
            .add_source_files(entries.clone())
            .build();

        let debug = container.debug_section.unwrap();
        assert_eq!(debug.source_files, entries);
    }

    #[test]
    fn builder_when_add_fb_type_then_included_in_type_section() {
        use crate::id_types::FbTypeId;
        use crate::type_section::{FbTypeDescriptor, FieldEntry, FieldType};

        let desc = FbTypeDescriptor {
            type_id: FbTypeId::new(7),
            fields: vec![FieldEntry {
                field_type: FieldType::I32,
                field_extra: 0,
            }],
        };

        let container = ContainerBuilder::new()
            .num_variables(0)
            .add_fb_type(desc.clone())
            .build();

        let ts = container.type_section.unwrap();
        assert_eq!(ts.fb_types.len(), 1);
        assert_eq!(ts.fb_types[0], desc);
    }

    #[test]
    fn builder_default_when_constructed_then_matches_new() {
        let default_container = ContainerBuilder::default().num_variables(0).build();
        let new_container = ContainerBuilder::new().num_variables(0).build();

        assert_eq!(
            default_container.header.num_variables,
            new_container.header.num_variables
        );
        assert_eq!(
            default_container.code.functions.len(),
            new_container.code.functions.len()
        );
        assert_eq!(
            default_container.constant_pool.len(),
            new_container.constant_pool.len()
        );
    }
}
