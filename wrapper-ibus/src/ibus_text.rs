use zbus::zvariant::{Array, Dict, Signature, StructureBuilder, Value};

//IBusのserializable構造はすべて (s a{sv} <field...>) という形の
//variantで送る。先頭の文字列が型名、a{sv}は添付属性(通常は空)。
//署名はibus本体のibusserializable.c / ibus text, attrlist,
// lookuptableのserialize実装に合わせている。

fn empty_attachment() -> Value<'static> {
	let dict = Dict::new(&Signature::Str, &Signature::Variant);
	Value::Dict(dict)
}

fn variant_of(value: Value<'static>) -> Value<'static> {
	Value::Value(Box::new(value))
}

//IBusAttribute: (s a{sv} u u u u) = type, value, start_index, end_index
fn make_attribute(attr_type: u32, attr_value: u32, start_index: u32, end_index: u32) -> Value<'static> {
	let structure = StructureBuilder::new()
		.add_field(Value::from("IBusAttribute"))
		.add_field(empty_attachment())
		.add_field(Value::from(attr_type))
		.add_field(Value::from(attr_value))
		.add_field(Value::from(start_index))
		.add_field(Value::from(end_index))
		.build().expect("static ibus structure");
	Value::Structure(structure)
}

//IBusAttrList: (s a{sv} av)
fn make_attr_list(attr_list: Vec<Value<'static>>) -> Value<'static> {
	let mut array = Array::new(&Signature::Variant);
	for attr in attr_list {
		let _ = array.append(variant_of(attr));
	}
	let structure = StructureBuilder::new()
		.add_field(Value::from("IBusAttrList"))
		.add_field(empty_attachment())
		.add_field(Value::Array(array))
		.build().expect("static ibus structure");
	Value::Structure(structure)
}

//IBusText: (s a{sv} s v)
pub fn make_text(text: &str) -> Value<'static> {
	make_text_with_attr(text, Vec::new())
}

pub fn make_text_with_attr(text: &str, attr_list: Vec<Value<'static>>) -> Value<'static> {
	let structure = StructureBuilder::new()
		.add_field(Value::from("IBusText"))
		.add_field(empty_attachment())
		.add_field(Value::from(text.to_string()))
		.add_field(variant_of(make_attr_list(attr_list)))
		.build().expect("static ibus structure");
	Value::Structure(structure)
}

//preedit用: 全体に下線を引いたIBusText
pub fn make_preedit_text(text: &str) -> Value<'static> {
	let char_count = text.chars().count() as u32;
	//IBUS_ATTR_TYPE_UNDERLINE = 1, IBUS_ATTR_UNDERLINE_SINGLE = 1
	let attr_list = if char_count > 0 {
		vec![make_attribute(1, 1, 0, char_count)]
	} else {
		Vec::new()
	};
	make_text_with_attr(text, attr_list)
}

//IBusLookupTable: (s a{sv} u u b b i av av)
//= page_size, cursor_pos, cursor_visible, round, orientation, candidate, label
pub fn make_lookup_table(candidate_list: &[String], selected: u32, page_size: u32) -> Value<'static> {
	let mut candidate_array = Array::new(&Signature::Variant);
	for candidate in candidate_list {
		let _ = candidate_array.append(variant_of(make_text(candidate)));
	}
	//labelは空にしておくとpanel側が1,2,3...の既定ラベルを使う
	let label_array = Array::new(&Signature::Variant);
	let structure = StructureBuilder::new()
		.add_field(Value::from("IBusLookupTable"))
		.add_field(empty_attachment())
		.add_field(Value::from(page_size))
		.add_field(Value::from(selected))
		.add_field(Value::from(true))
		.add_field(Value::from(false))
		//IBUS_ORIENTATION_VERTICAL = 1
		.add_field(Value::from(1i32))
		.add_field(Value::Array(candidate_array))
		.add_field(Value::Array(label_array))
		.build().expect("static ibus structure");
	Value::Structure(structure)
}

//IBusPropList: (s a{sv} av)。プロパティは今のところ無しなので空。
pub fn make_empty_prop_list() -> Value<'static> {
	let array = Array::new(&Signature::Variant);
	let structure = StructureBuilder::new()
		.add_field(Value::from("IBusPropList"))
		.add_field(empty_attachment())
		.add_field(Value::Array(array))
		.build().expect("static ibus structure");
	Value::Structure(structure)
}

//SetSurroundingTextで渡されるIBusText variantから文字列を取り出す
pub fn extract_text(value: &Value<'_>) -> Option<String> {
	let inner = match value {
		Value::Value(v) => v.as_ref(),
		other => other,
	};
	let structure = match inner {
		Value::Structure(s) => s,
		_ => return None,
	};
	let field_list = structure.fields();
	if field_list.len() < 3 {
		return None;
	}
	match &field_list[2] {
		Value::Str(s) => Some(s.to_string()),
		_ => None,
	}
}
