/* should generate diagnostics */

// Every namespace in a declaration file is ambient.
export namespace DeclarationFile {
	type Id = string;
	interface Order {
		id: DeclarationFile.Id;
	}
	namespace Inner {
		type T = number;
		interface Box {
			value: DeclarationFile.Inner.T;
		}
	}
}
